import AppKit

/// 글 한 덩이. 폭이 모자라도 스스로 줄어들지 않는다.
@MainActor
public final class Label: NSTextField {
    public init(_ text: String, _ font: NSFont = Typeface.body, _ color: NSColor = Palette.text, wraps: Bool = false) {
        super.init(frame: .zero)
        stringValue = text
        self.font = font
        textColor = color
        isEditable = false
        isSelectable = false
        isBordered = false
        drawsBackground = false
        lineBreakMode = wraps ? .byWordWrapping : .byTruncatingTail
        maximumNumberOfLines = wraps ? 0 : 1
        cell?.wraps = wraps
        setContentCompressionResistancePriority(wraps ? .defaultLow : .required, for: .horizontal)
        setContentHuggingPriority(.required, for: .vertical)
        // 옆의 얇은 선에 맞춰 눌리지 않게 한다.
        setContentCompressionResistancePriority(.required, for: .vertical)
        sizeToFit()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }
}

/// 얇은 구분선
@MainActor
public final class Hairline: NSView {
    private let vertical: Bool
    public init(vertical: Bool = false) {
        self.vertical = vertical
        super.init(frame: .zero)
        setContentHuggingPriority(.required, for: vertical ? .horizontal : .vertical)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var intrinsicContentSize: NSSize { NSSize(width: vertical ? 1 : NSView.noIntrinsicMetric, height: vertical ? NSView.noIntrinsicMetric : 1) }
    public override func draw(_ dirtyRect: NSRect) { Palette.hairline.setFill(); bounds.fill() }
}

/// 한 가지 색으로 채운 바탕
@MainActor
open class Surface: NSView {
    private let color: NSColor
    public init(_ color: NSColor) { self.color = color; super.init(frame: .zero) }

    @available(*, unavailable)
    public required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    open override var isFlipped: Bool { true }
    open override func draw(_ dirtyRect: NSRect) { color.setFill(); bounds.fill() }
}

/// 켜고 끄는 칸. Tab으로 갈 수 있고 Space로 바꾼다.
@MainActor
public final class CheckBox: NSButton, ShowsAccent {
    private let change: @MainActor (Bool) -> Void

    public init(_ title: String, change: @escaping @MainActor (Bool) -> Void) {
        self.change = change
        super.init(frame: .zero)
        setButtonType(.switch)
        self.title = title
        font = Typeface.body
        target = self
        action = #selector(pressed)
        focusRingType = .exterior
        for axis in [NSLayoutConstraint.Orientation.horizontal, .vertical] {
            setContentCompressionResistancePriority(.required, for: axis)
            setContentHuggingPriority(.required, for: axis)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var acceptsFirstResponder: Bool { isEnabled && !refusesFirstResponder }
    public override var canBecomeKeyView: Bool { acceptsFirstResponder && !isHiddenOrHasHiddenAncestor }
    public override var isFlipped: Bool { true }
    public override var alignmentRectInsets: NSEdgeInsets { NSEdgeInsets() }
    public override var intrinsicContentSize: NSSize { NSSize(width: 20 + (title as NSString).size(withAttributes: [.font: Typeface.body]).width.rounded(.up) + 1, height: 18) }

    private var box: CGRect { CGRect(x: 0.5, y: 2, width: 14, height: 14) }

    /// 시스템의 체크 상자는 시스템의 강조색을 쓴다. 앱의 강조색은 하나여야 해서 직접 그린다.
    public override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: box.insetBy(dx: 0.5, dy: 0.5), xRadius: 4, yRadius: 4)
        if state == .off {
            (isEnabled ? Palette.field : Palette.hover).setFill()
            shape.fill()
            (isEnabled ? Palette.checkBorder : Palette.hairline).setStroke()
            shape.stroke()
        } else {
            (isEnabled ? accents.fill : Palette.fieldBorder).setFill()
            shape.fill()
            let mark = NSBezierPath()
            if state == .mixed {
                mark.move(to: NSPoint(x: box.minX + 4, y: box.midY)); mark.line(to: NSPoint(x: box.maxX - 4, y: box.midY))
            } else {
                mark.move(to: NSPoint(x: box.minX + 3.8, y: box.midY + 0.3)); mark.line(to: NSPoint(x: box.minX + 6.2, y: box.maxY - 4.2)); mark.line(to: NSPoint(x: box.maxX - 3.6, y: box.minY + 4.2))
            }
            mark.lineWidth = 1.7
            (mark.lineCapStyle, mark.lineJoinStyle) = (.round, .round)
            accents.on.setStroke()
            mark.stroke()
        }
        if isHighlighted { Palette.pressed.setFill(); shape.fill() }
        (title as NSString).draw(at: NSPoint(x: 20, y: 1.5), withAttributes: [.font: Typeface.body, .foregroundColor: isEnabled ? Palette.text : Palette.disabledText])
    }

    public override func drawFocusRingMask() { NSBezierPath(roundedRect: box, xRadius: 4, yRadius: 4).fill() }
    public override var focusRingMaskBounds: NSRect { box }

    /// `nil`은 섞인 값이다. 한 번 누르면 섞임으로 돌아가지 않는다.
    public func show(_ value: Bool?) {
        allowsMixedState = value == nil
        state = value.map { $0 ? .on : .off } ?? .mixed
    }

    @objc private func pressed() {
        if state == .mixed { state = .on }
        allowsMixedState = false
        change(state == .on)
    }
}

/// 대화상자 아래의 단추. 기본 단추만 강조색으로 칠한다.
@MainActor
public final class PushButton: NSButton, ShowsAccent {
    private let isPrimary: Bool
    private let act: @MainActor () -> Void

    public init(_ title: String, isPrimary: Bool = false, key: String = "", act: @escaping @MainActor () -> Void) {
        (self.isPrimary, self.act) = (isPrimary, act)
        super.init(frame: .zero)
        self.title = title
        isBordered = false
        focusRingType = .exterior
        keyEquivalent = key
        target = self
        action = #selector(pressed)
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .vertical)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }

    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { isEnabled }
    public override var canBecomeKeyView: Bool { isEnabled && !isHiddenOrHasHiddenAncestor }
    public override var intrinsicContentSize: NSSize {
        NSSize(width: max(72, (title as NSString).size(withAttributes: [.font: Typeface.body]).width.rounded(.up) + 28), height: Height.control)
    }

    public override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control)
        // 쓰지 않는 창에서는 시스템의 기본 단추처럼 보통 단추로 보인다.
        let filled = isPrimary && isEnabled && Activity.isActive(window)
        (filled ? accents.fill : isEnabled ? Palette.field : Palette.hover).setFill()
        shape.fill()
        if !filled { Palette.fieldBorder.setStroke(); shape.stroke() }
        if isHighlighted { Palette.pressed.setFill(); shape.fill() }
        let color = !isEnabled ? Palette.disabledText : filled ? accents.on : Palette.text
        let label = NSAttributedString(string: title, attributes: [.font: isPrimary ? Typeface.strong : Typeface.body, .foregroundColor: color])
        let size = label.size()
        label.draw(at: NSPoint(x: (bounds.width - size.width) / 2, y: (bounds.height - size.height) / 2))
    }

    public override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }
}

/// 몇 장 가운데 한 장을 보는 띠(속성 패널의 글자·문단·쪽·개체, 대화상자의 탭). ←→로 옮긴다.
@MainActor
public final class TabStrip: NSView {
    private var titles: [String]
    private let change: @MainActor (Int) -> Void
    public private(set) var selected = 0
    private let fills: Bool

    /// `fills`면 주어진 폭을 고르게 나눠 갖는다. `name`은 화면을 읽어 주는 기능이 이 묶음을 부를 이름이다. 장의 이름은 장마다 따로 읽힌다.
    public init(_ titles: [String], name: String = "탭", fills: Bool = false, change: @escaping @MainActor (Int) -> Void) {
        (self.titles, self.fills, self.change) = (titles, fills, change)
        super.init(frame: .zero)
        setAccessibilityElement(true)
        setAccessibilityRole(.tabGroup)
        setAccessibilityLabel(name)
        setAccessibilityValue(titles.first)
        setContentHuggingPriority(fills ? .defaultLow : .required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private var widths: [CGFloat] {
        let own = titles.map { (($0 as NSString).size(withAttributes: [.font: Typeface.strong]).width + 24).rounded(.up) }
        let spare = fills ? max(0, bounds.width - 4 - own.reduce(0, +)) / CGFloat(max(1, own.count)) : 0
        return own.map { $0 + spare }
    }

    public override var intrinsicContentSize: NSSize {
        NSSize(width: titles.map { (($0 as NSString).size(withAttributes: [.font: Typeface.strong]).width + 24).rounded(.up) }.reduce(4, +), height: Height.control)
    }
    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { true }
    public override var focusRingType: NSFocusRingType { get { .exterior } set {} }
    public override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }

    private func frames() -> [CGRect] {
        var x: CGFloat = 2
        return widths.map { width in
            defer { x += width }
            return CGRect(x: x, y: 2, width: width, height: bounds.height - 4)
        }
    }

    public override func draw(_ dirtyRect: NSRect) {
        Palette.hover.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill()
        for (index, frame) in frames().enumerated() {
            let on = index == selected
            if index == pressed, isInside, !on { Palette.pressed.setFill(); NSBezierPath(roundedRect: frame, xRadius: Radius.inner, yRadius: Radius.inner).fill() }
            if on {
                let shape = NSBezierPath(roundedRect: frame.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.inner, yRadius: Radius.inner)
                Palette.chosenTab.setFill(); shape.fill(); Palette.hairline.setStroke(); shape.stroke()
            }
            let label = NSAttributedString(string: titles[index], attributes: [.font: on ? Typeface.strong : Typeface.body, .foregroundColor: on ? Palette.text : Palette.secondaryText])
            let size = label.size()
            label.draw(at: NSPoint(x: frame.midX - size.width / 2, y: frame.midY - size.height / 2))
        }
    }

    private let spoken = SpokenParts()
    public override func accessibilityChildren() -> [Any]? {
        spoken.elements(of: self, frames().enumerated().map { index, frame in
            SpokenParts.Part(titles[index], .radioButton, .tabButtonSubrole, isChosen: index == selected, frame: frame) { [weak self] in self?.select(index) }
        })
    }

    /// 장의 이름만 바꾼다. 보던 장은 그대로다.
    public func rename(_ index: Int, _ title: String) {
        guard titles.indices.contains(index), titles[index] != title else { return }
        titles[index] = title
        if index == selected { setAccessibilityValue(title) }
        needsDisplay = true
    }

    public func select(_ index: Int) {
        guard titles.indices.contains(index), index != selected else { return }
        selected = index
        setAccessibilityValue(titles[index])
        needsDisplay = true
        change(index)
    }

    /// 누르고 있는 장. 누른 채 벗어나 놓으면 그만둔 것이다.
    private var pressed: Int? { didSet { needsDisplay = true } }
    private var isInside = false { didSet { if isInside != oldValue { needsDisplay = true } } }

    private func tab(at event: NSEvent) -> Int? {
        let point = convert(event.locationInWindow, from: nil)
        return frames().firstIndex { $0.contains(point) }
    }

    public override func mouseDown(with event: NSEvent) { (pressed, isInside) = (tab(at: event), true) }
    public override func mouseDragged(with event: NSEvent) { isInside = tab(at: event) == pressed }

    public override func mouseUp(with event: NSEvent) {
        let chosen = tab(at: event) == pressed ? pressed : nil
        pressed = nil
        chosen.map(select)
    }

    public override func keyDown(with event: NSEvent) {
        switch event.keyCode {
        case 0x7B: select(selected - 1)
        case 0x7C: select(selected + 1)
        default: super.keyDown(with: event)
        }
    }
}

/// 글 한 줄을 넣는 칸
@MainActor
public final class TextBox: FieldBox, NSTextFieldDelegate {
    public let input: NSTextField
    /// 치는 동안 계속 부른다.
    private let change: @MainActor (String) -> Void
    /// Return, ↑, ↓ 같은 키. 참이면 처리한 것이다.
    public var onKey: (@MainActor (Selector) -> Bool)?
    private let icon: NSImage?

    public init(_ name: String, placeholder: String = "", icon: Icon? = nil, isSecret: Bool = false, width: CGFloat? = nil, change: @escaping @MainActor (String) -> Void) {
        self.change = change
        self.icon = icon?.image(points: 11)
        if isSecret {
            let secret = NSSecureTextField(frame: .zero)
            (secret.isBordered, secret.drawsBackground, secret.font, secret.placeholderString) = (false, false, Typeface.body, placeholder)
            secret.placeholderAttributedString = InnerField.placeholder(placeholder)
            input = secret
        } else {
            input = InnerField(placeholder: placeholder)
        }
        super.init(frame: .zero)
        if let width { fixWidth(width) } else {
            translatesAutoresizingMaskIntoConstraints = false
            heightAnchor.constraint(equalToConstant: Height.control).isActive = true
        }
        input.delegate = self
        input.setAccessibilityLabel(name)
        addSubview(input)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 글에 섞인 부호와, 화면에 그것 대신 보일 이름. 지울 때는 통째로 지워진다.
    public var pieces: [(code: String, name: String)] = []

    /// 화면의 이름을 부호로 되돌린 글
    public var text: String {
        get { pieces.reduce(input.stringValue) { $0.replacingOccurrences(of: $1.name, with: $1.code) } }
        set {
            let shown = pieces.reduce(newValue) { $0.replacingOccurrences(of: $1.code, with: $1.name) }
            if input.stringValue != shown { input.stringValue = shown }
            seen = shown
        }
    }

    /// 마지막으로 본 글. 무엇을 고쳤는지는 이것과 견주어 안다.
    private var seen = ""

    /// 이름의 안쪽을 고쳤으면 그 이름을 통째로 뺀다. 반만 남은 이름은 부호로 돌아가지 못해 글로 들어간다. 고치지 않은 곳은 건드리지 않는다. 사람이 친 글에도 같은 괄호가 있을 수 있다.
    ///
    /// 고친 뒤의 글과, 커서가 있을 자리(UTF-16)를 준다. 고칠 것이 없으면 비어 있다.
    static func mended(_ old: String, _ new: String, _ names: [String]) -> (text: String, caret: Int)? {
        let (before, after) = (Array(old.utf16), Array(new.utf16))
        var head = 0
        while head < min(before.count, after.count), before[head] == after[head] { head += 1 }
        var tail = 0
        while tail < min(before.count, after.count) - head, before[before.count - 1 - tail] == after[after.count - 1 - tail] { tail += 1 }
        // 앞의 글에서 바뀐 곳과, 거기에 새로 든 글
        var (start, end) = (head, before.count - tail)
        let put = String(decoding: after[head..<(after.count - tail)], as: UTF16.self)
        let text = old as NSString
        var isTorn = false
        for name in names {
            var from = 0
            while case let place = text.range(of: name, options: .literal, range: NSRange(location: from, length: text.length - from)), place.location != NSNotFound {
                from = NSMaxRange(place)
                let isInside = start < NSMaxRange(place) && end > place.location
                let isWhole = start <= place.location && end >= NSMaxRange(place)
                guard isInside, !isWhole else { continue }
                (start, end, isTorn) = (min(start, place.location), max(end, NSMaxRange(place)), true)
            }
        }
        guard isTorn else { return nil }
        return (text.replacingCharacters(in: NSRange(location: start, length: end - start), with: put), start + (put as NSString).length)
    }

    override func enabledChanged() { input.isEnabled = isEnabled }

    public override func layout() {
        super.layout()
        let left: CGFloat = icon == nil ? 5 : 24
        input.frame = CGRect(x: left, y: 4, width: bounds.width - left - 6, height: 16)
    }

    public override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        if let icon {
            icon.colored(Palette.secondaryText, in: self).draw(in: CGRect(x: 8, y: (bounds.height - icon.size.height) / 2, width: icon.size.width, height: icon.size.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
    }

    public func controlTextDidChange(_ notification: Notification) {
        // 조합 중인 글자를 건드리면 입력기가 자리를 잃는다.
        if !pieces.isEmpty, (input.currentEditor() as? NSTextView)?.hasMarkedText() != true {
            if let own = Self.mended(seen, input.stringValue, pieces.map(\.name)) {
                input.stringValue = own.text
                // 글을 갈아 넣으면 커서가 옛 자리에 남아, 이어 지울 때 옆의 것까지 지운다.
                input.currentEditor()?.selectedRange = NSRange(location: own.caret, length: 0)
            }
            seen = input.stringValue
        }
        change(text)
    }
    public func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool { onKey?(selector) ?? false }
}
