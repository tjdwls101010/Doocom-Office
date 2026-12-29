import AppKit

/// 도구 단추. 그림만, 그림 옆 이름, 그림 아래 이름의 세 꼴이 있다.
@MainActor
public final class ToolButton: NSButton, ShowsAccent {
    public enum Look: Sendable { case icon, named, large, menu }

    public let look: Look
    private let picture: NSImage?
    private let name: String
    private var isHovering = false { didSet { if isHovering != oldValue { needsDisplay = true } } }
    /// 펼침 표시를 붙인다. 누르면 고를 것이 나온다는 뜻이다.
    public var opensMenu = false { didSet { opensOnPress = opensMenu; invalidateIntrinsicContentSize(); needsDisplay = true } }
    /// 보지 않은 새 것이 있다. 오른쪽 위에 점을 찍는다.
    public var hasNews = false { didSet { if hasNews != oldValue { setAccessibilityHelp(hasNews ? "새 답이 있음" : nil); needsDisplay = true } } }
    /// 놓을 때가 아니라 누르는 순간 한다. 펼침 표시 없이 메뉴를 여는 단추는 이것만 켠다.
    public var opensOnPress = false
    /// 상태줄처럼 낮은 줄에 놓는다. 켜진 바탕이 줄의 위아래 선에 닿지 않는다.
    public var isSlim = false { didSet { if isSlim != oldValue { invalidateIntrinsicContentSize(); setFrameSize(intrinsicContentSize) } } }
    /// 이 단추가 펼친 것이 펼쳐져 있다. 표시가 위를 보고, 화면을 읽어 주는 기능도 안다.
    public var isUnfolded = false { didSet { if isUnfolded != oldValue { cell?.setAccessibilityExpanded(isUnfolded); needsDisplay = true } } }
    private let act: @MainActor (ToolButton) -> Void

    public init(_ name: String, icon: Icon?, look: Look = .icon, isToggle: Bool = false, act: @escaping @MainActor (ToolButton) -> Void) {
        (self.name, self.look, self.act) = (name, look, act)
        picture = icon?.image(points: look == .large ? 19 : 13.5)
        super.init(frame: .zero)
        title = name
        isBordered = false
        setButtonType(.momentaryChange)
        allowsMixedState = isToggle
        focusRingType = .exterior
        target = self
        action = #selector(pressed)
        setAccessibilityLabel(name)
        if isToggle { setAccessibilityRole(.checkBox); setAccessibilitySubrole(.toggle); setAccessibilityValue("끔") }
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .vertical)
        setFrameSize(intrinsicContentSize)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act(self) }

    public override func mouseDown(with event: NSEvent) { if opensOnPress { openOnPress() } else { super.mouseDown(with: event) } }

    /// 편집 중인 글에서 초점을 빼앗지 않으면서, 대화상자에서는 Tab으로 갈 수 있게 한다.
    public var takesFocus = false
    public override var acceptsFirstResponder: Bool { isEnabled && (takesFocus || KeyboardNavigation.reachesButtons) }
    public override var canBecomeKeyView: Bool { acceptsFirstResponder && !isHiddenOrHasHiddenAncestor }

    /// 켜짐·섞임을 보여 준다. 단추를 눌렀다고 스스로 바뀌지 않는다. 문서가 바뀐 뒤에 다시 받는다.
    public func show(_ state: NSControl.StateValue) {
        guard self.state != state else { return }
        self.state = state
        setAccessibilityValue(state == .mixed ? "섞임" : state == .on ? "켬" : "끔")
        needsDisplay = true
    }

    // MARK: 크기

    private var font_: NSFont { look == .large ? Typeface.caption : Typeface.body }
    private var chevron: CGFloat { opensMenu ? (look == .large ? 0 : 10) : 0 }

    public override var intrinsicContentSize: NSSize {
        let label = (name as NSString).size(withAttributes: [.font: font_]).width.rounded(.up)
        switch look {
        case .icon: return isSlim ? NSSize(width: 24, height: 20) : NSSize(width: 26 + chevron, height: Height.control)
        case .named: return NSSize(width: 26 + label + 6 + chevron, height: Height.control)
        case .menu: return NSSize(width: label + 12 + chevron, height: Height.control)
        case .large: return NSSize(width: max(44, label + 12 + (opensMenu ? 8 : 0)), height: Height.large)
        }
    }

    // MARK: 그리기

    public override func draw(_ dirtyRect: NSRect) {
        let on = state != .off && allowsMixedState
        let shape = NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control)
        if on {
            accents.soft.setFill()
            shape.fill()
            markEdge(NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control))
        }
        if isEnabled, isHighlighted { Palette.pressed.setFill(); shape.fill() } else if isEnabled, isHovering { Palette.hover.setFill(); shape.fill() }
        // 쓰지 않는 창에서는 시스템의 도구 막대처럼 그림도 한 걸음 물러난다.
        let quiet = Activity.isActive(window) ? Palette.text : Palette.secondaryText
        let color = !isEnabled ? Palette.disabledText : on ? accents.ink : quiet
        let labelColor = !isEnabled ? Palette.disabledText : on ? accents.ink : look == .large ? Palette.secondaryText : quiet
        let label = NSAttributedString(string: name, attributes: [.font: font_, .foregroundColor: labelColor])
        let size = label.size()
        switch look {
        case .icon: drawPicture(in: CGRect(x: 0, y: 0, width: bounds.width - chevron, height: bounds.height), color)
        case .named:
            drawPicture(in: CGRect(x: 0, y: 0, width: 26, height: bounds.height), color)
            label.draw(at: NSPoint(x: 26, y: (bounds.height - size.height) / 2))
        case .menu: label.draw(at: NSPoint(x: 6, y: (bounds.height - size.height) / 2))
        case .large:
            drawPicture(in: CGRect(x: 0, y: 2, width: bounds.width, height: 30), color)
            label.draw(at: NSPoint(x: (bounds.width - size.width - (opensMenu ? 8 : 0)) / 2, y: 33))
        }
        if opensMenu {
            let at = look == .large ? NSPoint(x: (bounds.width + size.width) / 2 + 2, y: 40) : NSPoint(x: bounds.width - 9, y: bounds.midY)
            Chevron.draw(at: at, color: isEnabled ? Palette.secondaryText : Palette.disabledText, up: isUnfolded)
        }
        if hasNews { Palette.text.setFill(); NSBezierPath(ovalIn: CGRect(x: bounds.maxX - 8, y: 2, width: 6, height: 6)).fill() }
        // 섞인 값은 색만으로 알 수 없으므로 아래에 짧은 줄을 하나 긋는다.
        if state == .mixed, on { color.setFill(); CGRect(x: bounds.midX - 4, y: bounds.maxY - 3, width: 8, height: 1.5).fill() }
    }

    private func drawPicture(in rect: CGRect, _ color: NSColor) {
        guard let picture else { return }
        let size = picture.size
        let place = CGRect(x: rect.midX - size.width / 2, y: rect.midY - size.height / 2, width: size.width, height: size.height)
        picture.colored(color, in: self).draw(in: place, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }

    public override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }
    public override var isFlipped: Bool { true }

    // MARK: 마우스가 올라왔을 때

    public override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect], owner: self))
    }

    public override func mouseEntered(with event: NSEvent) { isHovering = true }
    public override func mouseExited(with event: NSEvent) { isHovering = false }
}

@MainActor
public enum Chevron {
    /// 아래로 펼친다는 표시
    public static func draw(at center: NSPoint, color: NSColor, up: Bool = false) {
        let path = NSBezierPath()
        let way: CGFloat = up ? -1 : 1
        path.move(to: NSPoint(x: center.x - 2.8, y: center.y - 1.4 * way))
        path.line(to: NSPoint(x: center.x, y: center.y + 1.4 * way))
        path.line(to: NSPoint(x: center.x + 2.8, y: center.y - 1.4 * way))
        path.lineWidth = 1.2
        (path.lineCapStyle, path.lineJoinStyle) = (.round, .round)
        color.setStroke()
        path.stroke()
    }
}

extension NSImage {
    /// 틀 그림을 색으로 칠한다.
    @MainActor
    public func colored(_ color: NSColor, in view: NSView) -> NSImage {
        let own = self
        return NSImage(size: size, flipped: false) { rect in
            view.effectiveAppearance.performAsCurrentDrawingAppearance {
                own.draw(in: rect)
                color.set()
                rect.fill(using: .sourceIn)
            }
            return true
        }
    }
}
