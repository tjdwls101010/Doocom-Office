import AppKit
import DesignSystem
import DoocomKit

/// 바뀐 줄 바로 아래에 뜨는 판: 옛 글과 지금 글, 앞뒤로 가기, 그 자리에서 할 일.
///
/// 종이 위에 놓이므로 화면이 어두워도 밝다. 종이는 늘 희고, 판은 그 줄에 붙은 쪽지다.
@MainActor
final class ChangePeek: NSView {
    /// 할 일 하나. 할 수 없으면 까닭이 있다.
    struct Deed {
        var title: String
        var isPrimary = false
        var refusal: String?
        var act: @MainActor () -> Void
    }

    static let widest: CGFloat = 420
    /// 토막마다의 줄들
    private let groups: [[DiffLine]]
    private var lines: DiffLines
    private let foot = NSStackView()
    let next: ToolButton
    /// 마우스가 판에 들어오고 나갔다.
    var onHover: (Bool) -> Void = { _ in }

    init(_ groups: [[DiffLine]], place: String, spoken: String, onPlace: @escaping () -> Void, onGo: @escaping (Int) -> Void, deeds: [Deed]) {
        self.groups = groups
        lines = Self.told(groups, 3, limit: 6)
        next = ToolButton("다음 바뀐 곳", icon: .symbol("chevron.down")) { _ in onGo(1) }
        let back = ToolButton("이전 바뀐 곳", icon: .symbol("chevron.up")) { _ in onGo(-1) }
        let number = ToolButton(place, icon: nil, look: .menu) { _ in onPlace() }
        super.init(frame: .zero)
        appearance = NSAppearance(named: .aqua)
        number.toolTip = "목록에서 보기"
        for own in [back, next] { own.toolTip = own.title }
        for own in [number, back, next] { (own.takesFocus, own.isSlim) = (true, true) }
        let buttons = deeds.map { deed in
            let own = PillButton(deed.title, isPrimary: deed.isPrimary, height: 24, act: deed.act)
            (own.isEnabled, own.toolTip) = (deed.refusal == nil, deed.refusal)
            return own
        }
        foot.setViews([number, back, next, spacer()] + buttons, in: .leading)
        (foot.orientation, foot.spacing, foot.alignment) = (.horizontal, 6, .centerY)
        foot.setCustomSpacing(0, after: back)
        for own in [self.lines, foot] as [NSView] {
            own.translatesAutoresizingMaskIntoConstraints = true
            addSubview(own)
        }
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel(spoken)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect, .cursorUpdate], owner: self))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private static let (edge, bar): (CGFloat, CGFloat) = (6, 34)

    private static func told(_ groups: [[DiffLine]], _ count: Int, limit: Int) -> DiffLines {
        let left = groups.count - count
        return DiffLines(groups.prefix(count).flatMap { $0 } + (left > 0 ? [DiffLine(sign: .plain, body: "이 밖에 \(left)곳")] : []), isCompact: false, limit: limit)
    }

    /// 이 폭과 높이 안에서 알맞은 크기. 짧은 글에는 좁게 뜬다. 높이가 모자라면 글을 접는다: 단추가 잘리거나 바뀐 줄을 가리는 것보다 낫다. 온 글은 목록에 있다.
    func fitted(in room: CGSize) -> CGSize {
        let least = foot.fittingSize.width + Self.edge * 4
        var size = CGSize.zero
        for (count, limit) in [(3, 6), (3, 4), (3, 2), (2, 2), (1, 3), (1, 2), (1, 1)] {
            let own = Self.told(groups, count, limit: limit)
            // 옆의 판들이 본문을 덮어 몇십 포인트만 남았어도 단추는 다 보인다.
            let width = max(least, min(room.width, Self.widest, own.widest + Self.edge * 2))
            size = CGSize(width: width, height: Self.edge + own.height(in: width - Self.edge * 2) + Self.bar)
            own.translatesAutoresizingMaskIntoConstraints = true
            replaceSubview(lines, with: own)
            lines = own
            if size.height <= room.height { break }
        }
        return size
    }

    /// 초점이 가는 단추들
    var stops: [NSView] { foot.views }

    override var isFlipped: Bool { true }

    override func layout() {
        super.layout()
        let inner = bounds.width - Self.edge * 2
        lines.frame = CGRect(x: Self.edge, y: Self.edge, width: inner, height: lines.height(in: inner))
        foot.frame = CGRect(x: Self.edge, y: bounds.height - Self.bar, width: inner, height: Self.bar)
        FocusOrder.link(self)
    }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds, xRadius: Radius.panel, yRadius: Radius.panel)
        Palette.panel.setFill()
        shape.fill()
        let edge = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.panel - 0.5, yRadius: Radius.panel - 0.5)
        Palette.fieldBorder.setStroke()
        edge.stroke()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        wantsLayer = true
        guard let layer else { return }
        layer.masksToBounds = false
        (layer.shadowOpacity, layer.shadowRadius, layer.shadowOffset) = (0.22, 8, CGSize(width: 0, height: -2))
    }

    override func mouseEntered(with event: NSEvent) { onHover(true) }
    override func mouseExited(with event: NSEvent) { onHover(false) }
    override func cursorUpdate(with event: NSEvent) { NSCursor.arrow.set() }
    /// 판의 빈 곳을 누른 것이 밑의 본문으로 가지 않는다.
    override func mouseDown(with event: NSEvent) {}
    /// 판 위에서 굴려도 본문이 구른다. 그러면 판은 진다.
    weak var scroller: NSScrollView?
    override func scrollWheel(with event: NSEvent) { scroller?.scrollWheel(with: event) }
}
