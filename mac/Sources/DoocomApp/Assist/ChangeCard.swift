import AppKit
import DesignSystem
import DoocomKit

/// 고친 곳들의 카드. 줄을 고르면 본문이 그곳으로 가고, 앞의 글과 단추가 펼쳐진다.
@MainActor
final class ChangeCard: Plate {
    private let rows = NSStackView()
    private var shown: (spots: [ReviewSpot], opened: UInt64?)?

    var onOpen: (ReviewSpot?) -> Void = { _ in }
    var onAccept: (ReviewSpot) -> Void = { _ in }
    var onRevert: (ReviewSpot) -> Void = { _ in }
    /// 묶음에 든 한 곳을 골랐다. 그 주소를 준다.
    var onGo: (String) -> Void = { _ in }

    init() {
        super.init()
        (rows.orientation, rows.spacing, rows.alignment) = (.vertical, 0, .leading)
        rows.pin(to: self, insets: NSEdgeInsets(top: 6, left: 6, bottom: 6, right: 6))
        setAccessibilityElement(true)
        setAccessibilityRole(.list)
        setAccessibilityLabel("고친 곳")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func update(_ spots: [ReviewSpot], opened: UInt64?) {
        guard shown?.spots != spots || shown?.opened != opened else { return }
        if let shown, shown.spots == spots {
            // 펼친 것만 달라졌으면 그 두 줄만 다시 만든다. 수백 곳을 화살표로 다닐 때마다 모두 만들면 늦다.
            self.shown = (spots, opened)
            for index in spots.indices where [shown.opened, opened].contains(spots[index].id) {
                let old = rows.arrangedSubviews[index]
                let hadFocus = FocusOrder.holds(old, in: window)
                old.removeFromSuperview()
                let row = add(spots[index], at: index, isOpen: spots[index].id == opened)
                if hadFocus { window?.makeFirstResponder(row) }
            }
            if let panel = sequence(first: self as NSView, next: \.superview).first(where: { $0 is AssistPanel }) { FocusOrder.link(panel) }
            return
        }
        // 초점이 있던 줄은 다시 만든 뒤에도 그 줄이다.
        let focused = rows.arrangedSubviews.firstIndex { FocusOrder.holds($0, in: window) }
        shown = (spots, opened)
        rows.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for (index, spot) in spots.enumerated() { add(spot, at: index, isOpen: spot.id == opened) }
        if let focused, !spots.isEmpty { window?.makeFirstResponder(rows.arrangedSubviews[min(focused, spots.count - 1)]) }
    }

    @discardableResult
    private func add(_ spot: ReviewSpot, at index: Int, isOpen: Bool) -> ChangeRow {
        let row = ChangeRow(spot, isOpen: isOpen)
        row.onPress = { [weak self] in self?.onOpen(isOpen ? nil : spot) }
        row.onMove = { [weak self] way in self?.move(from: spot, way) ?? false }
        row.onAccept = { [weak self] in self?.onAccept(spot) }
        row.onRevert = { [weak self] in self?.onRevert(spot) }
        row.onGo = { [weak self] in self?.onGo($0) }
        // 끼운 줄은 뷰의 차례도 제자리여야 Tab이 보이는 차례로 다닌다.
        if rows.arrangedSubviews.indices.contains(index) { rows.addSubview(row, positioned: .below, relativeTo: rows.arrangedSubviews[index]) }
        rows.insertArrangedSubview(row, at: index)
        row.widthAnchor.constraint(equalTo: rows.widthAnchor).isActive = true
        return row
    }

    /// 화살표로 앞뒤의 줄을 고른다.
    private func move(from spot: ReviewSpot, _ way: Int) -> Bool {
        guard let spots = shown?.spots, let at = spots.firstIndex(where: { $0.id == spot.id }), spots.indices.contains(at + way) else { return false }
        window?.makeFirstResponder(rows.arrangedSubviews[at + way])
        onOpen(spots[at + way])
        return true
    }

    func row(_ id: UInt64) -> NSView? { shown?.spots.firstIndex { $0.id == id }.map { rows.arrangedSubviews[$0] } }
}

/// 카드의 한 줄
@MainActor
final class ChangeRow: NSView, HoldsStops {
    private let spot: ReviewSpot
    private let isOpen: Bool
    var onPress: () -> Void = {}
    var onMove: (Int) -> Bool = { _ in false }
    var onAccept: () -> Void = {}
    var onRevert: () -> Void = {}
    var onGo: (String) -> Void = { _ in }
    /// 묶음의 곳은 먼저 이만큼만 보인다.
    private static let parts = 8
    private static let side: CGFloat = 8
    private static let textWidth = AssistPanel.width - 32 - 12 - side * 2

    init(_ spot: ReviewSpot, isOpen: Bool) {
        (self.spot, self.isOpen) = (spot, isOpen)
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        focusRingType = .exterior
        let left = spot.changeCount - 1
        let lines = DiffLines(DiffLine.of(spot, isOpen: isOpen), isCompact: !isOpen, more: !isOpen && left > 0 ? "외 \(left.formatted())" : nil, ground: isOpen ? Palette.panel : nil)
        var parts: [NSView] = [ChangeHead(spot.number, ReviewWords.place(spot), isOpen: isOpen), lines]
        if isOpen {
            if !spot.parts.isEmpty { parts.append(self.parts()) }
            parts.append(buttons())
        }
        let body = column(parts, spacing: 3)
        if isOpen { body.setCustomSpacing(Space.small, after: parts[parts.count - 2]) }
        body.translatesAutoresizingMaskIntoConstraints = false
        addSubview(body)
        for own in parts.prefix(2) { own.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true }
        NSLayoutConstraint.activate([
            body.topAnchor.constraint(equalTo: topAnchor, constant: 7), body.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Self.side), body.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Self.side), body.bottomAnchor.constraint(equalTo: bottomAnchor, constant: isOpen ? -10 : -7),
        ])
        toolTip = isOpen ? nil : DiffLine.of(spot, isOpen: false).map(\.text).joined(separator: "\n")
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        // 단추의 안에 든 글은 읽는 기능이 들어가 보지 않는 일이 많다. 앞의 글까지 줄의 말에 넣는다.
        setAccessibilityLabel(ReviewWords.spoken(spot, isOpen: isOpen, acts: spot.canRevert ? "수락과 되돌리기 있음" : "수락 있음"))
        setAccessibilityExpanded(isOpen)
        setAccessibilityCustomActions([NSAccessibilityCustomAction(name: "수락") { [weak self] in self?.onAccept(); return true }] + (spot.canRevert ? [NSAccessibilityCustomAction(name: "되돌리기") { [weak self] in self?.onRevert(); return true }] : []))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 따로 되돌릴 수 없는 까닭과 다른 길
    static func refusal(_ spot: ReviewSpot) -> String { spot.kind == .begun ? "새 문서를 만든 뒤에 고친 것이 있어 따로 되돌릴 수 없습니다. 되돌리기(⌘Z)로 하나씩 되돌리세요" : "다른 곳의 수정과 이어져 있어 따로 되돌릴 수 없습니다. ‘모두 되돌리기’로 함께 되돌릴 수 있습니다" }

    private func buttons() -> NSView {
        let accept = PillButton("수락", isPrimary: true, height: 26) { [weak self] in self?.onAccept() }
        let revert = PillButton("되돌리기", height: 26) { [weak self] in self?.onRevert() }
        revert.isEnabled = spot.canRevert
        revert.toolTip = spot.canRevert ? nil : Self.refusal(spot)
        return row([accept, revert], spacing: 6)
    }

    /// 묶음에 든 곳들. 누르면 본문의 그곳으로 간다.
    private func parts() -> NSView {
        let rows = spot.parts.map { part in PartRow(part) { [weak self] in self?.onGo(part.at) } }
        let list = column(rows, spacing: 0)
        for row in rows { row.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true }
        list.widthAnchor.constraint(equalToConstant: Self.textWidth).isActive = true
        guard rows.count > Self.parts else { return list }
        for row in rows.dropFirst(Self.parts) { row.isHidden = true }
        let more = ToolButton("\(rows.count - Self.parts)곳 더 보기", icon: nil, look: .menu) { button in
            for row in rows { row.isHidden = false }
            // 펼친 줄도 Tab으로 닿고, 초점은 처음 펼친 줄로 간다.
            if let panel = sequence(first: button as NSView, next: \.superview).first(where: { $0 is AssistPanel }) { FocusOrder.link(panel) }
            button.window?.makeFirstResponder(rows[Self.parts])
            button.isHidden = true
        }
        more.takesFocus = true
        list.addArrangedSubview(more)
        return list
    }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { !isHiddenOrHasHiddenAncestor }

    override func draw(_ dirtyRect: NSRect) {
        guard isOpen else { return }
        Palette.hover.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: Radius.row, yRadius: Radius.row).fill()
    }

    override func mouseDown(with event: NSEvent) { onPress() }
    /// 글을 눌러도 줄이 눌린다. 단추는 제가 받는다.
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let hit = super.hitTest(point) else { return nil }
        return hit is NSButton ? hit : self
    }

    override func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: if !onMove(-1) { NSSound.beep() }
        case .downArrow: if !onMove(1) { NSSound.beep() }
        case .carriageReturn, .enter: onPress()
        case _ where event.charactersIgnoringModifiers == " ": onPress()
        default: super.keyDown(with: event)
        }
    }

    override func accessibilityPerformPress() -> Bool { onPress(); return true }
    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.row, yRadius: Radius.row).fill() }
    override var focusRingMaskBounds: NSRect { bounds }
}

/// 템플릿을 채운 곳 하나. 글의 앞부분과 쪽이다.
@MainActor
final class PartRow: NSButton {
    private let page: String
    private let act: () -> Void
    private var isHovering = false { didSet { if isHovering != oldValue { needsDisplay = true } } }

    init(_ part: ReviewSpot.Part, act: @escaping () -> Void) {
        (page, self.act) = (part.page.map { "\($0)쪽" } ?? "", act)
        super.init(frame: .zero)
        let text = part.text?.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        title = text.map { $0.isEmpty ? "빈칸" : $0 } ?? "지운 문단"
        (isBordered, focusRingType, target, action) = (false, .exterior, self, #selector(pressed))
        heightAnchor.constraint(equalToConstant: Height.control).isActive = true
        setAccessibilityLabel("\(title), \(page)")
        toolTip = title
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Height.control) }
    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { !isHiddenOrHasHiddenAncestor }
    override func mouseEntered(with event: NSEvent) { isHovering = true }
    override func mouseExited(with event: NSEvent) { isHovering = false }

    override func draw(_ dirtyRect: NSRect) {
        if isHovering || isHighlighted {
            (isHighlighted ? Palette.pressed : Palette.hover).setFill()
            NSBezierPath(roundedRect: bounds.insetBy(dx: -6, dy: 0), xRadius: Radius.control, yRadius: Radius.control).fill()
        }
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        let side = NSAttributedString(string: page, attributes: [.font: Typeface.digits, .foregroundColor: Palette.secondaryText])
        let text = NSAttributedString(string: title, attributes: [.font: Typeface.body, .foregroundColor: Palette.text, .paragraphStyle: style])
        side.draw(at: NSPoint(x: bounds.maxX - side.size().width, y: (bounds.height - side.size().height) / 2))
        text.draw(in: CGRect(x: 0, y: (bounds.height - text.size().height) / 2, width: bounds.width - side.size().width - 10, height: text.size().height))
    }

    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    override var focusRingMaskBounds: NSRect { bounds }
}

/// 카드와 종이 위에 똑같이 놓이는 번호
@MainActor
final class Badge: NSView {
    private let number: Int

    init(_ number: Int) {
        self.number = number
        super.init(frame: .zero)
        fixed(width: 18, height: 18)
        setAccessibilityElement(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override func draw(_ dirtyRect: NSRect) { Self.draw(number, in: bounds, fill: Palette.text, ink: Palette.onText) }

    /// 두 자리부터는 옆으로 길어진다.
    static func draw(_ number: Int, in rect: CGRect, fill: NSColor, ink: NSColor) {
        fill.setFill()
        NSBezierPath(roundedRect: rect, xRadius: rect.height / 2, yRadius: rect.height / 2).fill()
        let text = NSAttributedString(string: "\(number)", attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: rect.height * (number > 99 ? 0.44 : 0.58), weight: .semibold), .foregroundColor: ink])
        let size = text.size()
        text.draw(at: NSPoint(x: rect.midX - size.width / 2, y: rect.midY - size.height / 2))
    }
}
