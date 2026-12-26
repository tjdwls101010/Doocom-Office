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
        // 초점이 있던 줄은 다시 만든 뒤에도 그 줄이다.
        let focused = rows.arrangedSubviews.firstIndex { FocusOrder.holds($0, in: window) }
        shown = (spots, opened)
        rows.arrangedSubviews.forEach { $0.removeFromSuperview() }
        // 이름의 폭은 카드에서 가장 긴 것에 맞춘다. 줄마다 다르면 값이 들쭉날쭉하다.
        let names = spots.map { ($0.label ?? $0.page.map { "\($0)쪽" } ?? "").size(withAttributes: [.font: Typeface.body]).width.rounded(.up) + 1 }
        let width = min(84, max(28, names.max() ?? 0))
        for spot in spots {
            let row = ChangeRow(spot, isOpen: spot.id == opened, nameWidth: width)
            row.onPress = { [weak self] in self?.onOpen(spot.id == opened ? nil : spot) }
            row.onMove = { [weak self] way in self?.move(from: spot, way) ?? false }
            row.onAccept = { [weak self] in self?.onAccept(spot) }
            row.onRevert = { [weak self] in self?.onRevert(spot) }
            rows.addArrangedSubview(row)
            row.widthAnchor.constraint(equalTo: rows.widthAnchor).isActive = true
        }
        if let focused, !spots.isEmpty { window?.makeFirstResponder(rows.arrangedSubviews[min(focused, spots.count - 1)]) }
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
    private static let head: CGFloat = 34
    /// 번호 다음에 글이 시작하는 곳과, 펼친 글의 폭
    private static let left: CGFloat = 36
    private static let textWidth = AssistPanel.width - 32 - 12 - left - 10
    /// 앞의 글은 먼저 이만큼만 보인다. 새 글은 본문에 온전히 있어 이보다 길면 자른다.
    private static let shortest = 2
    private static let most = 12

    init(_ spot: ReviewSpot, isOpen: Bool, nameWidth: CGFloat) {
        (self.spot, self.isOpen) = (spot, isOpen)
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        focusRingType = .exterior
        let words = ReviewWords.line(spot)
        let badge = Badge(spot.number)
        let name = Label(words.name, Typeface.body, Palette.secondaryText)
        let value = Label(words.value, NSFont.systemFont(ofSize: 12.5, weight: .medium), Palette.text, wraps: isOpen)
        (name.toolTip, value.toolTip) = (words.name, isOpen ? nil : words.value)
        for own in [name, value] { own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal) }
        value.setContentHuggingPriority(.defaultLow, for: .horizontal)
        for view in [badge, name, value] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            badge.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8), badge.topAnchor.constraint(equalTo: topAnchor, constant: 8),
            name.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Self.left), name.topAnchor.constraint(equalTo: topAnchor, constant: 9.5),
        ])
        if isOpen { open(name, value) } else {
            // 이름이 없는 곳은 값이 왼쪽까지 온다.
            NSLayoutConstraint.activate([
                name.widthAnchor.constraint(equalToConstant: nameWidth), value.leadingAnchor.constraint(equalTo: leadingAnchor, constant: words.name.isEmpty ? Self.left : Self.left + nameWidth + 8),
                value.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10), value.topAnchor.constraint(equalTo: topAnchor, constant: 9), heightAnchor.constraint(equalToConstant: Self.head),
            ])
        }
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        // 단추의 안에 든 글은 읽는 기능이 들어가 보지 않는 일이 많다. 앞의 글까지 줄의 말에 넣는다.
        setAccessibilityLabel(ReviewWords.spoken(spot, isOpen: isOpen))
        setAccessibilityExpanded(isOpen)
        setAccessibilityCustomActions([NSAccessibilityCustomAction(name: "수락") { [weak self] in self?.onAccept(); return true }] + (spot.canRevert ? [NSAccessibilityCustomAction(name: "되돌리기") { [weak self] in self?.onRevert(); return true }] : []))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 펼친 줄. 이름은 첫 줄에 혼자 두고, 앞의 글과 새 글은 그 아래에서 온 폭을 쓴다.
    private func open(_ name: Label, _ value: Label) {
        let changed = ReviewWords.changed(spot)
        value.maximumNumberOfLines = Self.most
        value.cell?.truncatesLastVisibleLine = true
        if let changed { value.attributedStringValue = Self.told(changed.new, Palette.text) } else if let after = spot.after?.trimmingCharacters(in: .whitespacesAndNewlines), !after.isEmpty, [.text, .added, .rebuilt].contains(spot.kind) { (value.stringValue, value.toolTip) = (after, after) }
        value.removeFromSuperview()
        var stack: [NSView] = [value]
        if let before = spot.before?.trimmingCharacters(in: .whitespacesAndNewlines), !before.isEmpty, spot.kind != .added, spot.kind != .removed, spot.after?.isEmpty == false {
            let old = Label(before, Typeface.body, Palette.secondaryText, wraps: true)
            (old.maximumNumberOfLines, old.toolTip) = (Self.shortest, before)
            if let changed { old.attributedStringValue = Self.told(changed.old, Palette.secondaryText) }
            old.cell?.truncatesLastVisibleLine = true
            old.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            old.setAccessibilityLabel("앞의 글: \(before)")
            stack.insert(old, at: 0)
            // 두 줄을 넘으면 다 볼 수 있어야 한다. 도움말은 마우스가 있어야 뜬다.
            let room = CGSize(width: Self.textWidth, height: .greatestFiniteMagnitude)
            if old.attributedStringValue.boundingRect(with: room, options: [.usesLineFragmentOrigin]).height > 34 {
                let more = ToolButton("앞의 글 더 보기", icon: nil, look: .menu) { button in
                    old.maximumNumberOfLines = 0
                    old.invalidateIntrinsicContentSize()
                    button.isHidden = true
                }
                more.takesFocus = true
                stack.insert(more, at: 1)
            }
        }
        let accept = PillButton("수락", isPrimary: true, height: 26) { [weak self] in self?.onAccept() }
        let revert = PillButton("되돌리기", height: 26) { [weak self] in self?.onRevert() }
        revert.isEnabled = spot.canRevert
        revert.toolTip = spot.canRevert ? nil : "다른 곳의 수정과 이어져 있어 따로 되돌릴 수 없습니다. ‘모두 되돌리기’로 함께 되돌릴 수 있습니다"
        let body = column(stack + [row([accept, revert], spacing: 6)], spacing: 4)
        body.setCustomSpacing(8, after: value)
        body.translatesAutoresizingMaskIntoConstraints = false
        addSubview(body)
        for own in stack where own is Label { own.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true }
        NSLayoutConstraint.activate([
            name.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -10),
            body.topAnchor.constraint(equalTo: topAnchor, constant: name.stringValue.isEmpty ? 9 : 29), body.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Self.left), body.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10), body.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -10),
        ])
    }

    /// 바뀐 말만 굵다.
    private static func told(_ own: ReviewWords.Excerpt, _ color: NSColor) -> NSAttributedString {
        let (out, style) = (NSMutableAttributedString(), NSMutableParagraphStyle())
        (style.lineSpacing, style.lineBreakStrategy) = (2, .hangulWordPriority)
        for (text, weight) in [(own.head, NSFont.Weight.regular), (own.body, .semibold), (own.tail, .regular)] { out.append(NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: 12.5, weight: weight), .foregroundColor: weight == .regular ? Palette.secondaryText : color, .paragraphStyle: style])) }
        return out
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
