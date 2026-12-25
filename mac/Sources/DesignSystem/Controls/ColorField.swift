import AppKit

/// 색 고르기. 누르면 색표가 펼쳐진다. 값은 `#rrggbb`이고, 색이 없으면 `none`이다.
@MainActor
public final class ColorField: NSButton {
    private let allowsNone: Bool
    private let picture: NSImage?
    private let change: @MainActor (String) -> Void
    public private(set) var value: String?
    private var popover: NSPopover?

    /// `icon`이 있으면 리본에 놓는 꼴이다. 그림 아래에 지금 색을 띠로 보인다.
    public init(_ name: String, icon: Icon? = nil, allowsNone: Bool = false, change: @escaping @MainActor (String) -> Void) {
        (self.allowsNone, self.change) = (allowsNone, change)
        picture = icon?.image(points: 12)
        super.init(frame: .zero)
        isBordered = false
        focusRingType = .exterior
        target = self
        action = #selector(open)
        // 그리지는 않지만, 정하지 않으면 "버튼"이라고 읽힌다.
        title = name
        toolTip = name
        setAccessibilityLabel(name)
        setAccessibilityRole(.colorWell)
        setFrameSize(intrinsicContentSize)
        setContentCompressionResistancePriority(.required, for: .vertical)
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var intrinsicContentSize: NSSize { NSSize(width: picture == nil ? 52 : 34, height: Height.control) }
    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { picture == nil && isEnabled }
    public override var canBecomeKeyView: Bool { acceptsFirstResponder && !isHiddenOrHasHiddenAncestor }

    public func show(_ value: String?) {
        self.value = value
        setAccessibilityValue(value == "none" ? "색 없음" : value ?? "섞임")
        needsDisplay = true
    }

    public override func draw(_ dirtyRect: NSRect) {
        let swatch: CGRect
        if let picture {
            let color = isEnabled ? Palette.text : Palette.disabledText
            if isEnabled, isHighlighted { Palette.pressed.setFill(); NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
            let size = picture.size
            picture.colored(color, in: self).draw(in: CGRect(x: 13 - size.width / 2, y: 9.5 - size.height / 2, width: size.width, height: size.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            swatch = CGRect(x: 5, y: 18, width: 16, height: 3)
        } else {
            FieldFrame.draw(in: bounds, isEnabled: isEnabled)
            swatch = CGRect(x: 5, y: 5, width: bounds.width - 24, height: bounds.height - 10)
        }
        if let color = value.flatMap(NSColor.init(hex:)) {
            color.withAlphaComponent(isEnabled ? 1 : 0.35).setFill()
            swatch.fill()
            // 바탕과 같은 색(어두운 화면의 검정, 밝은 화면의 흰색)도 어디 있는지 보이게 한다.
            (picture == nil ? Palette.hairline : Palette.fieldBorder).setStroke()
            NSBezierPath(rect: picture == nil ? swatch : swatch.insetBy(dx: -0.5, dy: -0.5)).stroke()
        } else if value == "none" {
            Palette.fieldBorder.setStroke()
            NSBezierPath(rect: swatch.insetBy(dx: 0.5, dy: 0.5)).stroke()
            if picture == nil {
                let slash = NSBezierPath()
                slash.move(to: NSPoint(x: swatch.minX, y: swatch.maxY)); slash.line(to: NSPoint(x: swatch.maxX, y: swatch.minY))
                Palette.danger.setStroke(); slash.stroke()
            }
        }
        Chevron.draw(at: NSPoint(x: bounds.maxX - (picture == nil ? 10 : 6), y: bounds.midY), color: isEnabled ? Palette.secondaryText : Palette.disabledText)
    }

    public override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }

    public func choose(_ value: String) {
        show(value)
        change(value)
    }

    /// 이 칸이 고치는 문서의 창을 쓰고 있는가. 대화상자의 칸이면 그것이 붙은 문서 창을 본다.
    private var isInMainWindow: Bool {
        guard let window, window.isVisible else { return false }
        return NSApplication.shared.mainWindow === (window.sheetParent ?? window.parent ?? window)
    }

    @objc private func open() {
        let grid = ColorGrid(selected: value, allowsNone: allowsNone, isOurs: { [weak self] in self?.isInMainWindow ?? false }) { [weak self] value in
            self?.popover?.close()
            self?.choose(value)
        }
        let popover = NSPopover()
        popover.behavior = .transient
        popover.contentViewController = NSViewController()
        popover.contentViewController?.view = grid
        popover.show(relativeTo: bounds, of: self, preferredEdge: .maxY)
        self.popover = popover
    }
}

/// 색표. 화살표로 옮기고 Return으로 고른다.
@MainActor
public final class ColorGrid: NSView {
    private static let columns = 10
    /// 회색 한 줄과, 색상마다 밝은 것부터 어두운 것까지. 사무 문서에서 인쇄해도 구별되는 색들이다.
    static let colors: [String] = {
        let grays = ["#000000", "#262626", "#404040", "#595959", "#7f7f7f", "#a6a6a6", "#bfbfbf", "#d9d9d9", "#f2f2f2", "#ffffff"]
        let hues: [CGFloat] = [0, 0.055, 0.115, 0.16, 0.33, 0.47, 0.55, 0.61, 0.74, 0.90]
        let tones: [(CGFloat, CGFloat)] = [(0.18, 1), (0.45, 0.98), (0.85, 0.90), (0.95, 0.65), (0.95, 0.40)]
        return grays + tones.flatMap { tone in hues.map { NSColor(colorSpace: .sRGB, hue: $0, saturation: tone.0, brightness: tone.1, alpha: 1).hex } }
    }()

    private let choose: @MainActor (String) -> Void
    private let allowsNone: Bool
    private var index: Int
    private let selected: String?

    /// 이 표가 고치는 문서의 창이 지금 쓰는 창인가. 색 창은 앱에 하나라, 다른 문서로 옮겨 간 뒤에도 앞의 표에 색을 보낸다.
    private let isOurs: @MainActor () -> Bool

    public init(selected: String?, allowsNone: Bool, isOurs: @escaping @MainActor () -> Bool = { true }, choose: @escaping @MainActor (String) -> Void) {
        (self.selected, self.allowsNone, self.isOurs, self.choose) = (selected, allowsNone, isOurs, choose)
        index = Self.colors.firstIndex { $0 == selected?.lowercased() } ?? 0
        super.init(frame: CGRect(x: 0, y: 0, width: 244, height: allowsNone ? 212 : 184))
        let more = ToolButton("다른 색…", icon: .symbol("eyedropper"), look: .named) { [weak self] _ in self?.openPanel() }
        more.frame.origin = NSPoint(x: 8, y: bounds.maxY - 32)
        addSubview(more)
        if allowsNone {
            let none = ToolButton("색 없음", icon: .symbol("circle.slash"), look: .named) { [weak self] _ in self?.choose("none") }
            none.frame.origin = NSPoint(x: 8, y: bounds.maxY - 60)
            addSubview(none)
        }
        setAccessibilityElement(true)
        setAccessibilityRole(.grid)
        setAccessibilityLabel("색표")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { true }
    public override func viewDidMoveToWindow() { window?.makeFirstResponder(self) }

    private func cell(_ index: Int) -> CGRect {
        let row = index / Self.columns
        return CGRect(x: 12 + CGFloat(index % Self.columns) * 22, y: 12 + CGFloat(row) * 22 + (row > 0 ? 6 : 0), width: 20, height: 20)
    }

    public override func draw(_ dirtyRect: NSRect) {
        for (index, hex) in Self.colors.enumerated() {
            let rect = cell(index)
            let shape = NSBezierPath(roundedRect: rect.insetBy(dx: 0.5, dy: 0.5), xRadius: 3, yRadius: 3)
            NSColor(hex: hex)?.setFill()
            shape.fill()
            Palette.hairline.setStroke()
            shape.stroke()
            if index == self.index || hex == selected?.lowercased() {
                let ring = NSBezierPath(roundedRect: rect.insetBy(dx: -1.5, dy: -1.5), xRadius: 4, yRadius: 4)
                ring.lineWidth = 2
                Palette.accent.setStroke()
                ring.stroke()
            }
        }
    }

    public override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        if let hit = Self.colors.indices.first(where: { cell($0).contains(point) }) { choose(Self.colors[hit]) }
    }

    public override func keyDown(with event: NSEvent) {
        let count = Self.colors.count
        switch event.keyCode {
        case 0x7B: index = max(0, index - 1)
        case 0x7C: index = min(count - 1, index + 1)
        case 0x7E: index = max(index % Self.columns, index - Self.columns)
        case 0x7D: index = min(count - 1, index + Self.columns)
        case 0x24, 0x31: choose(Self.colors[index])
        default: return super.keyDown(with: event)
        }
        needsDisplay = true
    }

    private func openPanel() {
        let panel = NSColorPanel.shared
        panel.setTarget(self)
        panel.setAction(#selector(picked(_:)))
        panel.isContinuous = false
        // 색 창이 떠 있는 동안 이 표가 살아 있어야 고른 색을 받는다.
        objc_setAssociatedObject(panel, &Self.owner, self, .OBJC_ASSOCIATION_RETAIN)
        panel.makeKeyAndOrderFront(nil)
    }

    private static var owner: UInt8 = 0
    @objc private func picked(_ panel: NSColorPanel) { take(panel.color) }

    /// 색 창에서 고른 색. 다른 문서를 쓰고 있으면 뒤에 있는 문서를 바꾸게 되므로 버린다.
    public func take(_ color: NSColor) { if isOurs() { choose(color.hex) } }
}

extension NSColor {
    public convenience init?(hex: String) {
        guard hex.count == 7, hex.hasPrefix("#"), let value = UInt32(hex.dropFirst(), radix: 16) else { return nil }
        self.init(srgbRed: CGFloat(value >> 16 & 0xFF) / 255, green: CGFloat(value >> 8 & 0xFF) / 255, blue: CGFloat(value & 0xFF) / 255, alpha: 1)
    }

    public var hex: String {
        guard let own = usingColorSpace(.sRGB) else { return "#000000" }
        let byte = { (value: CGFloat) in Int((min(max(value, 0), 1) * 255).rounded()) }
        return String(format: "#%02x%02x%02x", byte(own.redComponent), byte(own.greenComponent), byte(own.blueComponent))
    }
}
