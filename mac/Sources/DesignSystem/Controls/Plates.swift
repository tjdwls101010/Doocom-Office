import AppKit

/// 둥근 판. 두컴 AI의 카드와 입력판이다.
@MainActor
open class Plate: NSView {
    private let radius: CGFloat
    /// 그림자가 짙어진다. 치고 있는 입력판이다.
    public var isRaised = false { didSet { if isRaised != oldValue { needsDisplay = true } } }

    public init(radius: CGFloat = Radius.card) {
        self.radius = radius
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        // 그림자는 판의 바깥에 그려진다.
        clipsToBounds = false
    }

    @available(*, unavailable)
    public required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    open override var isFlipped: Bool { true }

    open override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds, xRadius: radius, yRadius: radius)
        if let context = NSGraphicsContext.current?.cgContext {
            // 비치는 판의 밑에 그림자가 비치지 않게 바깥에만 그린다.
            context.saveGState()
            let ring = NSBezierPath(rect: bounds.insetBy(dx: -20, dy: -20))
            ring.append(shape)
            ring.windingRule = .evenOdd
            ring.addClip()
            context.setShadow(offset: CGSize(width: 0, height: -1), blur: isRaised ? 10 : 3, color: NSColor.black.withAlphaComponent(isRaised ? 0.18 : 0.10).cgColor)
            NSColor.black.setFill()
            shape.fill()
            context.restoreGState()
        }
        Palette.plate.setFill()
        shape.fill()
        let edge = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.25, dy: 0.25), xRadius: radius, yRadius: radius)
        edge.lineWidth = 0.5
        Palette.fieldBorder.setStroke()
        edge.stroke()
    }
}

/// 여럿 가운데 고른 것을 말하는 밝은 판. 탭과 목록의 줄이 쓴다.
@MainActor
public enum ChosenPlate {
    /// `isResting`은 쓰지 않는 윈도우다. 뜬 것처럼 보이지 않게 그림자를 거둔다.
    public static func draw(in rect: CGRect, radius: CGFloat, isResting: Bool = false) {
        let shape = NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius)
        NSGraphicsContext.saveGraphicsState()
        let shadow = NSShadow()
        (shadow.shadowColor, shadow.shadowOffset, shadow.shadowBlurRadius) = (NSColor.black.withAlphaComponent(0.12), NSSize(width: 0, height: -0.5), 1.5)
        if !isResting { shadow.set() }
        (isResting ? Palette.chosen.withAlphaComponent(0.6) : Palette.chosen).setFill()
        shape.fill()
        NSGraphicsContext.restoreGraphicsState()
        Palette.hairline.setStroke()
        shape.lineWidth = 0.5
        shape.stroke()
    }
}

/// 알약 단추. 주된 것은 강조색이 아니라 먹색으로 칠한다.
@MainActor
public final class PillButton: NSButton {
    private let isPrimary: Bool
    private let floats: Bool
    private let height: CGFloat
    private let act: @MainActor () -> Void
    private var isHovering = false { didSet { if isHovering != oldValue { needsDisplay = true } } }

    /// `floats`면 글 위에 떠 있다. 비치는 색으로 칠하면 뒤의 글과 단추의 글이 포개진다.
    public init(_ title: String, isPrimary: Bool = false, floats: Bool = false, height: CGFloat = 30, act: @escaping @MainActor () -> Void) {
        (self.isPrimary, self.floats, self.height, self.act) = (isPrimary, floats, height, act)
        super.init(frame: .zero)
        self.title = title
        isBordered = false
        setButtonType(.momentaryChange)
        focusRingType = .exterior
        target = self
        action = #selector(pressed)
        translatesAutoresizingMaskIntoConstraints = false
        for axis in [NSLayoutConstraint.Orientation.horizontal, .vertical] {
            setContentHuggingPriority(.required, for: axis)
            setContentCompressionResistancePriority(.required, for: axis)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private static let font = NSFont.systemFont(ofSize: 12.5, weight: .medium)

    @objc private func pressed() { act() }
    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { isEnabled }
    public override var canBecomeKeyView: Bool { isEnabled && !isHiddenOrHasHiddenAncestor }
    public override var intrinsicContentSize: NSSize { NSSize(width: (title as NSString).size(withAttributes: [.font: Self.font]).width.rounded(.up) + 26, height: height) }

    public override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds, xRadius: height / 2, yRadius: height / 2)
        (floats ? Palette.panel : isPrimary && isEnabled ? Palette.text : Palette.hover).setFill()
        shape.fill()
        if floats {
            let edge = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: height / 2, yRadius: height / 2)
            Palette.fieldBorder.setStroke()
            edge.stroke()
        }
        if isEnabled, isHighlighted || isHovering { (isHighlighted ? Palette.pressed : Palette.hover).setFill(); shape.fill() }
        let color = !isEnabled ? Palette.disabledText : isPrimary ? Palette.onText : Palette.text
        let label = NSAttributedString(string: title, attributes: [.font: Self.font, .foregroundColor: color])
        label.draw(at: NSPoint(x: (bounds.width - label.size().width) / 2, y: (bounds.height - label.size().height) / 2))
    }

    public override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: height / 2, yRadius: height / 2).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }

    public override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect], owner: self))
    }

    public override func mouseEntered(with event: NSEvent) { isHovering = true }
    public override func mouseExited(with event: NSEvent) { isHovering = false }
}

/// 이름이 적힌 작은 조각. `onClose`가 있으면 ×로 뗄 수 있고, `onPress`가 있으면 누를 수 있다.
@MainActor
public final class Chip: NSView {
    private let icon: NSImage?
    /// 색을 입히지 않고 그대로 그리는 그림(회사의 로고). 어두운 바탕의 것을 따로 받는다.
    private let mark: (@MainActor (_ dark: Bool) -> NSImage?)?
    private let title: String
    private let opensMenu: Bool
    private let isRound: Bool
    private let onPress: (@MainActor (Chip) -> Void)?
    private var close: CloseMark?

    public init(_ title: String, icon: Icon? = nil, mark: (@MainActor (_ dark: Bool) -> NSImage?)? = nil, opensMenu: Bool = false, isRound: Bool = false, onPress: (@MainActor (Chip) -> Void)? = nil, onClose: (@MainActor () -> Void)? = nil) {
        (self.title, self.icon, self.mark, self.opensMenu, self.isRound, self.onPress) = (title, icon?.image(points: 10.5), mark, opensMenu, isRound, onPress)
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        toolTip = title
        setAccessibilityElement(true)
        setAccessibilityRole(onPress == nil ? .staticText : opensMenu ? .popUpButton : .button)
        setAccessibilityLabel(title)
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        setContentHuggingPriority(.required, for: .horizontal)
        focusRingType = .exterior
        if let onClose {
            let own = CloseMark("\(title) 제거", act: onClose)
            close = own
            addSubview(own)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private static let font = NSFont.systemFont(ofSize: 11.5, weight: .medium)
    private static let height: CGFloat = 24
    private var left: CGFloat { mark != nil ? 27 : icon == nil ? 10 : 23 }
    private var right: CGFloat { close != nil ? 22 : opensMenu ? 18 : 10 }

    public override var isFlipped: Bool { true }
    public override var intrinsicContentSize: NSSize { NSSize(width: (title as NSString).size(withAttributes: [.font: Self.font]).width.rounded(.up) + left + right, height: Self.height) }
    public override func layout() {
        super.layout()
        close?.frame = CGRect(x: bounds.width - 22, y: 2, width: 20, height: 20)
    }

    public override func draw(_ dirtyRect: NSRect) {
        let radius = isRound ? bounds.height / 2 : Radius.chip
        Palette.hover.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: radius, yRadius: radius).fill()
        if let icon {
            let size = icon.size
            icon.colored(Palette.secondaryText, in: self).draw(in: CGRect(x: 13 - size.width / 2, y: (bounds.height - size.height) / 2, width: size.width, height: size.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
        mark?(effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua)?.draw(in: CGRect(x: 9, y: (bounds.height - 13) / 2, width: 13, height: 13), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: [.interpolation: NSImageInterpolation.high.rawValue])
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingMiddle
        (title as NSString).draw(in: CGRect(x: left, y: 4.5, width: bounds.width - left - right + 1, height: 16), withAttributes: [.font: Self.font, .foregroundColor: Palette.text, .paragraphStyle: style])
        if opensMenu { Chevron.draw(at: NSPoint(x: bounds.width - 11, y: bounds.midY), color: Palette.secondaryText) }
    }

    // MARK: 누르기

    public override var acceptsFirstResponder: Bool { onPress != nil }
    public override var canBecomeKeyView: Bool { onPress != nil && !isHiddenOrHasHiddenAncestor }
    public override func mouseDown(with event: NSEvent) { if onPress == nil { super.mouseDown(with: event) } else { onPress?(self) } }
    public override func keyDown(with event: NSEvent) {
        if onPress != nil, [" ", "\r"].contains(event.charactersIgnoringModifiers) { onPress?(self); return }
        if let close, [.delete, .deleteForward, .backspace].contains(event.specialKey) { return close.performClick(nil) }
        super.keyDown(with: event)
    }
    public override func accessibilityPerformPress() -> Bool {
        guard let onPress else { return false }
        onPress(self)
        return true
    }
    public override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.chip, yRadius: Radius.chip).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }
}

/// 조각 끝의 작은 ×
@MainActor
public final class CloseMark: NSButton {
    private let act: @MainActor () -> Void
    private var isHovering = false { didSet { if isHovering != oldValue { needsDisplay = true } } }

    public init(_ name: String, act: @escaping @MainActor () -> Void) {
        self.act = act
        super.init(frame: .zero)
        (isBordered, title, toolTip, focusRingType) = (false, "", name, .exterior)
        setButtonType(.momentaryChange)
        setAccessibilityLabel(name)
        (target, action) = (self, #selector(pressed))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
    public override var isFlipped: Bool { true }
    public override var intrinsicContentSize: NSSize { NSSize(width: 20, height: 20) }
    public override var acceptsFirstResponder: Bool { true }
    public override var canBecomeKeyView: Bool { !isHiddenOrHasHiddenAncestor }

    public override func draw(_ dirtyRect: NSRect) {
        let path = NSBezierPath()
        let (center, reach) = (CGPoint(x: bounds.midX, y: bounds.midY), CGFloat(2.8))
        path.move(to: CGPoint(x: center.x - reach, y: center.y - reach)); path.line(to: CGPoint(x: center.x + reach, y: center.y + reach))
        path.move(to: CGPoint(x: center.x + reach, y: center.y - reach)); path.line(to: CGPoint(x: center.x - reach, y: center.y + reach))
        (path.lineWidth, path.lineCapStyle) = (1.3, .round)
        (isHovering || isHighlighted ? Palette.text : Palette.secondaryText).setStroke()
        path.stroke()
    }

    public override func drawFocusRingMask() { NSBezierPath(ovalIn: bounds.insetBy(dx: 2, dy: 2)).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }
    public override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect], owner: self))
    }
    public override func mouseEntered(with event: NSEvent) { isHovering = true }
    public override func mouseExited(with event: NSEvent) { isHovering = false }
}

/// 일하는 동안 도는 구슬과, 지금 하는 일. 글 위로 빛이 천천히 지나간다. 움직임을 줄였거나 쓰지 않는 창에서는 멈춰 있다.
@MainActor
public final class WorkingLine: NSView {
    private static let dots = 14
    public var text = "" { didSet { if text != oldValue { setAccessibilityLabel(text); needsDisplay = true } } }
    /// 언제 시작했는가. 10초가 넘으면 지난 시간을 함께 보인다. 오래 걸려도 멈춘 것이 아님을 안다.
    public var since: Date?
    private var elapsed: String? {
        guard let since, case let seconds = Int(Date.now.timeIntervalSince(since)), seconds >= 10 else { return nil }
        return seconds < 60 ? "\(seconds)초" : "\(seconds / 60)분 \(seconds % 60)초"
    }
    private var shownElapsed: String?
    private var timer: Timer?
    private var phase: CGFloat = 0
    /// 시험은 이것을 바꾼다.
    public static var moves: (NSWindow?) -> Bool = { Activity.isActive($0) && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    public init() {
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        setAccessibilityElement(true)
        setAccessibilityRole(.staticText)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var isFlipped: Bool { true }
    public override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: 20) }

    public override func viewDidMoveToWindow() { super.viewDidMoveToWindow(); run() }
    public override func viewDidHide() { super.viewDidHide(); run() }
    public override func viewDidUnhide() { super.viewDidUnhide(); run() }

    /// 보일 때만 돈다. 끝난 답마다 타이머가 남으면 쉬는 동안에도 배터리를 쓴다.
    private func run() {
        guard window != nil, !isHiddenOrHasHiddenAncestor else {
            timer?.invalidate()
            return timer = nil
        }
        guard timer == nil else { return }
        let own = Timer(timeInterval: 1 / 30, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                // 움직임을 줄였어도 지난 시간은 간다.
                if self.elapsed != self.shownElapsed { self.needsDisplay = true }
                guard Self.moves(self.window) else { return }
                self.phase += 1 / 30
                self.needsDisplay = true
            }
        }
        RunLoop.main.add(own, forMode: .common)
        timer = own
    }

    public override func draw(_ dirtyRect: NSRect) {
        // 구 위에 고르게 놓은 점들이 세로축으로 돈다. 뒤로 간 점은 작고 옅다.
        let center = CGPoint(x: 8, y: bounds.midY)
        for index in 0..<Self.dots {
            let height = 1 - 2 * (CGFloat(index) + 0.5) / CGFloat(Self.dots)
            let around = CGFloat(index) * 2.399963 + phase * 1.6
            let reach = (1 - height * height).squareRoot()
            let depth = (cos(around) * reach + 1) / 2
            let size = 1.2 + depth * 1.3
            Palette.text.withAlphaComponent(0.25 + 0.65 * depth).setFill()
            NSBezierPath(ovalIn: CGRect(x: center.x + sin(around) * reach * 6 - size / 2, y: center.y + height * 6 - size / 2, width: size, height: size)).fill()
        }
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        shownElapsed = elapsed
        let time = shownElapsed.map { NSAttributedString(string: $0, attributes: [.font: Typeface.digits, .foregroundColor: Palette.secondaryText]) }
        time?.draw(at: CGPoint(x: bounds.width - (time?.size().width ?? 0), y: (bounds.height - (time?.size().height ?? 0)) / 2))
        let place = CGRect(x: 24, y: (bounds.height - 17) / 2, width: bounds.width - 24 - (time.map { $0.size().width.rounded(.up) + 10 } ?? 0), height: 17)
        let own = NSAttributedString(string: text, attributes: [.font: Typeface.reading, .foregroundColor: Palette.secondaryText, .paragraphStyle: style])
        own.draw(with: place, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
        guard Self.moves(window), let context = NSGraphicsContext.current?.cgContext else { return }
        // 빛은 글자에만 얹힌다.
        let at = (phase / 2.4).truncatingRemainder(dividingBy: 1) * (min(own.size().width, place.width) + 80) - 40
        context.saveGState()
        context.clip(to: CGRect(x: place.minX + at - 24, y: place.minY, width: 48, height: place.height))
        NSAttributedString(string: text, attributes: [.font: Typeface.reading, .foregroundColor: Palette.text, .paragraphStyle: style]).draw(with: place, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
        context.restoreGState()
    }
}

extension Label {
    /// 좁은 판에서 여러 줄로 읽는 글. 낱말의 가운데에서 줄이 바뀌지 않는다.
    public func tell(_ text: String) {
        let style = NSMutableParagraphStyle()
        (style.lineSpacing, style.lineBreakStrategy) = (2, .hangulWordPriority)
        attributedStringValue = NSAttributedString(string: text, attributes: [.font: font ?? Typeface.reading, .foregroundColor: textColor ?? Palette.text, .paragraphStyle: style])
    }
}
