import AppKit
import DesignSystem

/// 리본의 탭 줄 양 끝에 놓는 도구. 간결 구성에서는 탭의 자리에 넣기 단추가 온다.
///
/// 폭이 모자라면 아래의 차례로 줄인다. 가장 좁은 윈도우에서도 공유 말고는 모두 보이고 눌린다. 공유는 파일 메뉴와 ⌘K에도 있다.
@MainActor
final class ToolRow: NSView {
    static let height: CGFloat = 34

    /// 좁아지며 하나씩 더해지는 것
    private enum Step: Int, CaseIterable, Comparable {
        case whole, noShare, bareSearch, bareInsert, tightTabs
        static func < (one: Step, other: Step) -> Bool { one.rawValue < other.rawValue }
    }

    private static let leading: [CommandID] = ["view.sidebar", "edit.undo", "edit.redo"]
    private static let insert: [CommandID] = ["table.create", "insert.picture", "insert.textbox", "insert.footnote", "insert.click-here", "page.break.page"]
    private static let trailing: [CommandID] = ["file.share", "view.inspector", "view.assist"]
    private static let (gap, side): (CGFloat, CGFloat) = (4, Space.small)

    private weak var host: CommandHost?
    private let controls: ControlSet
    private let tools: [CommandID: ToolButton]
    /// 넣기 단추. 이름이 있는 것과 없는 것의 두 벌을 두고 하나만 보인다.
    private let (named, bare): ([ToolButton], [ToolButton])
    private let search: PaletteButton
    private let bareSearch: ToolButton
    private let line = Hairline()
    private var (layout_, hasAssistant) = (ChromeLayout.ribbon, false)
    private var step = Step.whole

    /// 리본의 탭이 안쪽 여백이 이만큼일 때 차지하는 폭
    var tabsWidth: (_ padding: CGFloat) -> CGFloat = { _ in 0 }
    /// 리본의 탭이 시작하는 곳과 안쪽 여백
    private(set) var tabs: (start: CGFloat, padding: CGFloat) = (0, 24)

    init(host: CommandHost) {
        self.host = host
        let own = ControlSet(host: host)
        controls = own
        tools = Dictionary(uniqueKeysWithValues: (Self.leading + Self.trailing).map { ($0, own.button($0)) })
        named = Self.insert.map { own.button($0, .named, short: $0 == "table.create" ? "표" : nil) }
        bare = Self.insert.map { own.button($0) }
        search = PaletteButton { [weak host] in host?.perform("view.palette") }
        bareSearch = own.button("view.palette")
        super.init(frame: .zero)
        // 초점과 화면을 읽어 주는 차례가 보이는 차례다.
        for view in Self.leading.compactMap({ tools[$0] }) + [line] + named + bare + [search, bareSearch] + Self.trailing.compactMap({ tools[$0] }) as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = true
            addSubview(view)
        }
        setAccessibilityElement(true)
        setAccessibilityRole(.toolbar)
        setAccessibilityLabel("도구 막대")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Self.height) }

    /// 이 기능의 단추. 좁아서 빠졌으면 없다.
    func button(_ command: CommandID) -> NSView? { tools[command].flatMap { $0.isHidden ? nil : $0 } }

    func update(_ state: DocumentState) {
        tellKeys(state)
        tools["view.assist"]?.hasNews = state.assist.hasNews
        guard (layout_, hasAssistant) != (state.view.layout, state.assist.isOn) else { return }
        (layout_, hasAssistant) = (state.view.layout, state.assist.isOn)
        needsLayout = true
    }

    /// 단추마다 이름과 단축키를 말한다. 설정에서 단축키를 바꾸면 다시 부른다.
    func tellKeys(_ state: DocumentState) {
        controls.update(state)
        search.keys = bareSearch.toolTip?.components(separatedBy: "  ").dropFirst().first ?? ""
    }

    // MARK: 자리

    private func width(_ own: [NSView]) -> CGFloat { own.reduce(0) { $0 + $1.frame.width } + Self.gap * CGFloat(max(0, own.count - 1)) }

    private func trailing(at step: Step) -> [NSView] {
        let shown = Self.trailing.filter { $0 == "file.share" ? step < .noShare : $0 == "view.assist" ? hasAssistant : true }
        return [step < .bareSearch ? search : bareSearch] + shown.compactMap { tools[$0] }
    }

    private func middle(at step: Step) -> CGFloat { layout_ == .compact ? width(step < .bareInsert ? named : bare) : tabsWidth(Self.padding(at: step)) }
    private static func padding(at step: Step) -> CGFloat { step < .tightTabs ? 24 : 14 }

    override func layout() {
        super.layout()
        let leading = Self.leading.compactMap { tools[$0] }
        // 선의 양쪽
        let start = Self.side + width(leading) + Space.small * 2 + 1
        step = Step.allCases.first { start + middle(at: $0) + Space.medium + width(trailing(at: $0)) + Self.side <= bounds.width } ?? .tightTabs
        var x = place(leading, from: Self.side)
        line.frame = CGRect(x: x + Space.small, y: (Self.height - 16) / 2, width: 1, height: 16)
        x = start
        let (isCompact, showsNames) = (layout_ == .compact, step < .bareInsert)
        for own in named { own.isHidden = !isCompact || !showsNames }
        for own in bare { own.isHidden = !isCompact || showsNames }
        if isCompact { _ = place(showsNames ? named : bare, from: x) }
        // 글자가 시작하는 곳이 아니라 누를 곳의 시작이다. 선과 글자 사이는 안쪽 여백이 벌린다.
        tabs = (x - Space.small, Self.padding(at: step))
        let right = trailing(at: step)
        for own in [search, bareSearch] + Self.trailing.compactMap({ tools[$0] }) as [NSView] { own.isHidden = !right.contains(own) }
        _ = place(right, from: bounds.width - Self.side - width(right))
    }

    private func place(_ own: [NSView], from x: CGFloat) -> CGFloat {
        var x = x
        for view in own {
            view.setFrameOrigin(CGPoint(x: x, y: (Self.height - view.frame.height) / 2))
            x += view.frame.width + Self.gap
        }
        return x - (own.isEmpty ? 0 : Self.gap)
    }

    /// 첫 단추에 초점을 둔다. Tab은 이 줄 안을 돈다.
    func takeFocus() {
        FocusOrder.link(self)
        FocusOrder.stops(in: self).first.map { _ = window?.makeFirstResponder($0) }
    }

    override func cancelOperation(_ sender: Any?) { host?.returnToDocument() }

    /// 빈 곳은 아래의 리본이 받는다. 거기에 탭이 있다.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        return hit === self || hit === line ? nil : hit
    }
}

/// 찾기 칸처럼 생긴 단추. 누르면 ⌘K 판이 열린다.
@MainActor
final class PaletteButton: NSButton, ShowsAccent {
    private let act: () -> Void
    /// 지금의 단축키. 없을 수 있다.
    var keys = "" {
        didSet {
            guard keys != oldValue else { return }
            toolTip = [title, keys].filter { !$0.isEmpty }.joined(separator: "  ")
            needsDisplay = true
        }
    }

    init(act: @escaping () -> Void) {
        self.act = act
        super.init(frame: CGRect(x: 0, y: 0, width: 208, height: Height.control))
        title = CommandTable["view.palette"].name
        isBordered = false
        focusRingType = .exterior
        target = self
        action = #selector(pressed)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
    override var acceptsFirstResponder: Bool { KeyboardNavigation.reachesButtons }
    override var canBecomeKeyView: Bool { acceptsFirstResponder && !isHiddenOrHasHiddenAncestor }
    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    override var focusRingMaskBounds: NSRect { bounds }
    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: 208, height: Height.control) }

    override func draw(_ dirtyRect: NSRect) {
        (isHighlighted ? Palette.pressed : Palette.hover).setFill()
        NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill()
        // 대비 증가를 켰으면 어디까지가 누를 곳인지 선으로도 보인다.
        if Activity.marksEdges() {
            Palette.fieldBorder.setStroke()
            NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control).stroke()
        }
        let icon = Icon.symbol("magnifyingglass").image(points: 11)
        icon.isTemplate = true
        Palette.secondaryText.set()
        let look: [NSAttributedString.Key: Any] = [.font: Typeface.body, .foregroundColor: Palette.secondaryText]
        icon.colored(Palette.secondaryText, in: self).draw(in: CGRect(x: 9, y: (bounds.height - icon.size.height) / 2, width: icon.size.width, height: icon.size.height), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        (title as NSString).draw(at: NSPoint(x: 28, y: 4), withAttributes: look)
        let key = NSAttributedString(string: keys, attributes: look)
        key.draw(at: NSPoint(x: bounds.maxX - key.size().width - 9, y: 4))
    }
}
