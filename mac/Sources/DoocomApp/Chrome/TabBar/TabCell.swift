import AppKit
import DesignSystem

/// 탭 줄의 한 칸: 집 그림이나 문서. 누르고 끄는 것은 줄(`TabBarView`)이 맡는다.
@MainActor
class TabPlate: NSView, ShowsAccent {
    static let height: CGFloat = 28
    /// 안에 든 닫기 단추와 곡선이 나란하다: 바깥 반지름에서 사이(5)를 뺀 것이 안쪽 반지름(3)이다.
    static let radius = Radius.chip

    /// 이 윈도우에 보이는 탭인가
    var isChosen = false { didSet { if isChosen != oldValue { changed() } } }
    var isOver = false { didSet { if isOver != oldValue { changed() } } }
    var isPressed = false { didSet { if isPressed != oldValue { needsDisplay = true } } }
    var onPress: () -> Void = {}

    init() {
        super.init(frame: CGRect(x: 0, y: 0, width: 36, height: Self.height))
        setAccessibilityElement(true)
        setAccessibilityRole(.radioButton)
        setAccessibilitySubrole(.tabButtonSubrole)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    func changed() {
        setAccessibilityValue(isChosen)
        setAccessibilitySelected(isChosen)
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds, xRadius: Self.radius, yRadius: Self.radius)
        if isChosen { ChosenPlate.draw(in: bounds.insetBy(dx: 0.5, dy: 0.5), radius: Self.radius) } else {
            (isPressed || isOver ? Palette.pressed : Palette.tab).setFill()
            shape.fill()
        }
        if isPressed, isChosen { Palette.hover.setFill(); shape.fill() }
        // 대비 증가를 켰으면 어디까지가 탭인지 선으로도 보인다.
        guard Activity.marksEdges() else { return }
        (isChosen ? accents.ink : Palette.fieldBorder).setStroke()
        let edge = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Self.radius, yRadius: Self.radius)
        edge.lineWidth = isChosen ? 1.5 : 1
        edge.stroke()
    }

    override func accessibilityPerformPress() -> Bool { onPress(); return true }
}

/// 줄의 맨 앞에 늘 있는 집. 글자가 없다: '홈'이라고 쓰면 리본의 '홈'과 겹친다.
@MainActor
final class HomeTab: TabPlate {
    static let width: CGFloat = 36

    override init() {
        super.init()
        setAccessibilityLabel("홈")
        toolTip = "홈"
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        let picture = Icon.symbol(isChosen ? "house.fill" : "house").image(points: 12.5)
        let color = Activity.isActive(window) ? Palette.text : Palette.secondaryText
        picture.colored(color, in: self).draw(in: CGRect(x: bounds.midX - picture.size.width / 2, y: bounds.midY - picture.size.height / 2, width: picture.size.width, height: picture.size.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }
}

/// 문서 하나의 탭: 종이 그림, 이름, 상태. 상태가 있는 탭은 마우스를 올려야 그 자리에 닫기가 나온다. 저장하지 않은 것이나 두컴 AI가 일하는 것이 가려지지 않는다.
@MainActor
final class TabCell: TabPlate {
    private(set) var document: OpenDocument
    private let (paper, name, mark) = (NSImageView(), FadingName(), NSStackView())
    let close: TabClose
    /// 이름을 고치는 칸. 있는 동안 이름과 상태가 비켜난다.
    private(set) var naming: NameField?
    private static let (start, side): (CGFloat, CGFloat) = (30, 10)

    init(_ document: OpenDocument, onClose: @escaping () -> Void) {
        (self.document, close) = (document, TabClose(act: onClose))
        super.init()
        paper.contentTintColor = Palette.secondaryText
        // 읽기 전용은 이름과 함께 말한다.
        paper.setAccessibilityElement(false)
        for view in [paper, name, mark, close] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = true
            addSubview(view)
        }
        mark.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([mark.centerXAnchor.constraint(equalTo: trailingAnchor, constant: -14), mark.centerYAnchor.constraint(equalTo: centerYAnchor)])
        setAccessibilityCustomActions([NSAccessibilityCustomAction(name: "탭 닫기") { onClose(); return true }])
    }

    func show(_ own: OpenDocument, at index: Int, of count: Int, isChosen: Bool) {
        let old = document
        (document, self.isChosen) = (own, isChosen)
        name.show(own.name, own.hint, isStrong: isChosen)
        if paper.image == nil || own.isLocked != old.isLocked { paper.image = Icon.symbol(own.isLocked ? "lock.fill" : "doc").image(points: own.isLocked ? 10.5 : 11.5) }
        if own.mark != old.mark || mark.arrangedSubviews.isEmpty {
            mark.arrangedSubviews.forEach { $0.removeFromSuperview() }
            own.mark.map { mark.addArrangedSubview(Self.view($0)) }
        }
        toolTip = own.detail
        setAccessibilityLabel([own.name + (own.hint.map { " (\($0))" } ?? ""), own.mark?.told, own.bound, "\(count)개 가운데 \(index + 1)번째"].compactMap { $0 }.joined(separator: ", "))
        changed()
    }

    private static func view(_ own: OpenDocument.Mark) -> NSView {
        switch own {
        case .working:
            let own = NSProgressIndicator()
            (own.style, own.controlSize) = (.spinning, .small)
            own.startAnimation(nil)
            return own
        case .toCheck(let count): return Label(count > 99 ? "99+" : "\(count)", Typeface.digits, Palette.accent)
        case .news, .unsaved:
            let picture = NSImageView()
            picture.image = Icon.symbol(own == .news ? "text.bubble" : "circle.fill").image(points: own == .news ? 11 : 6)
            picture.contentTintColor = own == .news ? Palette.accent : Palette.secondaryText
            return picture
        }
    }

    override func changed() {
        super.changed()
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let hasMark = document.mark != nil
        close.isHidden = naming != nil || !(isOver || isChosen && !hasMark)
        (mark.isHidden, name.isHidden) = (naming != nil || !close.isHidden, naming != nil)
        paper.frame = CGRect(x: Self.side, y: (bounds.height - 16) / 2, width: 14, height: 16)
        // 끝에 아무것도 없으면 이름이 거기까지 쓴다.
        let right = close.isHidden && !hasMark ? Self.side - 2 : 28
        name.frame = CGRect(x: Self.start, y: (bounds.height - 18) / 2, width: max(0, bounds.width - Self.start - right), height: 18)
        close.frame = CGRect(x: bounds.width - TabClose.side - 5, y: (bounds.height - TabClose.side) / 2, width: TabClose.side, height: TabClose.side)
        naming?.place(in: CGRect(x: Self.start - 3, y: (bounds.height - 18) / 2 + 1, width: 0, height: 17), room: bounds.width - Self.start - Self.side + 3)
    }

    // MARK: 이름

    /// 이름을 고치는 동안 다 보이는 데 필요한 폭
    var wanted: CGFloat? { naming.map { Self.start - 3 + $0.wanted + Self.side } }

    func startNaming(_ name: String, suffix: String, commit: @escaping (String) -> Bool, onEnd: @escaping (_ hadFocus: Bool) -> Void) -> NameField {
        let own = NameField(name, suffix: suffix, font: Typeface.body, in: self, commit: commit) { [weak self] hadFocus in
            self?.naming = nil
            self?.needsLayout = true
            onEnd(hadFocus)
        }
        naming = own
        needsLayout = true
        return own
    }
}

/// 탭 안의 닫기
@MainActor
final class TabClose: NSButton {
    static let side: CGFloat = 18
    private let act: () -> Void
    private var isOver = false { didSet { needsDisplay = true } }

    init(act: @escaping () -> Void) {
        self.act = act
        super.init(frame: CGRect(x: 0, y: 0, width: Self.side, height: Self.side))
        (title, isBordered, toolTip, refusesFirstResponder) = ("탭 닫기", false, "탭 닫기", true)
        (target, action) = (self, #selector(pressed))
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect], owner: self))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: Self.side, height: Self.side) }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseEntered(with event: NSEvent) { isOver = true }
    override func mouseExited(with event: NSEvent) { isOver = false }
    override func viewDidHide() { super.viewDidHide(); isOver = false }

    override func draw(_ dirtyRect: NSRect) {
        if isHighlighted || isOver {
            (isHighlighted ? Palette.pressed : Palette.hover).setFill()
            NSBezierPath(roundedRect: bounds, xRadius: Radius.inner, yRadius: Radius.inner).fill()
        }
        let cross = NSBezierPath()
        for (from, to) in [((6.0, 6.0), (12.0, 12.0)), ((12.0, 6.0), (6.0, 12.0))] { cross.move(to: NSPoint(x: from.0, y: from.1)); cross.line(to: NSPoint(x: to.0, y: to.1)) }
        (cross.lineWidth, cross.lineCapStyle) = (1.2, .round)
        (Activity.isActive(window) ? Palette.text : Palette.secondaryText).setStroke()
        cross.stroke()
    }
}
