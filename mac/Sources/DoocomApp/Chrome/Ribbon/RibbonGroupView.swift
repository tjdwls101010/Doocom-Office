import AppKit
import DesignSystem

/// 리본의 묶음 하나. 폭에 따라 세 단계로 접힌다: 다 폄, 이름과 덜 쓰는 칸을 숨김, 단추 하나.
@MainActor
final class RibbonGroupView: NSView {
    static let height: CGFloat = 84
    private static let padding: CGFloat = 10

    let group: RibbonLayout.Group
    private let controls: ControlSet
    private let host: CommandHost
    private lazy var contents: [RibbonContent] = (0...2).map { RibbonContent(group, level: $0, controls: controls, host: host) { [weak self] in self?.openAll($0) } }
    private var popover: NSPopover?
    /// 떠 있는 판에 펼친 것들. 판을 새로 열 때마다 새로 만든다.
    private var openControls: ControlSet?

    private(set) var level = 0

    init(_ group: RibbonLayout.Group, controls: ControlSet, host: CommandHost) {
        (self.group, self.controls, self.host) = (group, controls, host)
        super.init(frame: .zero)
        contents.forEach(addSubview)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel(group.title)
        fold(to: 0)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    private lazy var captionWidth = (group.title as NSString).size(withAttributes: [.font: Typeface.caption]).width.rounded(.up) + (group.dialog == nil ? 0 : 14)

    /// 단계마다의 폭. 접어도 좁아지지 않는 단계는 앞 단계와 같게 본다.
    lazy var widths: [CGFloat] = {
        let own = contents.map { max($0.frame.width, captionWidth) + Self.padding * 2 }
        return [own[0], min(own[0], own[1]), min(own[0], own[1], own[2])]
    }()

    func fold(to level: Int) {
        self.level = level
        for (index, content) in contents.enumerated() { content.isHidden = index != level }
        setFrameSize(NSSize(width: widths[level], height: Self.height))
        contents[level].frame.origin = NSPoint(x: ((bounds.width - contents[level].frame.width) / 2).rounded(), y: 6)
        needsDisplay = true
    }

    func update(_ state: DocumentState) { openControls?.update(state) }

    /// 접은 묶음을 떠 있는 판에 다 펴서 보인다.
    private func openAll(_ button: NSView) {
        let controls = ControlSet(host: host)
        openControls = controls
        let content = RibbonContent(group, level: 0, controls: controls, host: host) { _ in }
        let holder = Surface(Palette.panel)
        holder.frame = content.frame.insetBy(dx: -12, dy: -12)
        content.frame.origin = NSPoint(x: 12, y: 12)
        holder.addSubview(content)
        let popover = NSPopover()
        popover.behavior = .transient
        popover.contentViewController = NSViewController()
        popover.contentViewController?.view = holder
        popover.contentSize = holder.frame.size
        popover.show(relativeTo: button.bounds, of: button, preferredEdge: .maxY)
        self.popover = popover
    }

    override func draw(_ dirtyRect: NSRect) {
        guard level < 2 else { return }
        let caption = NSAttributedString(string: group.title, attributes: [.font: Typeface.caption, .foregroundColor: Palette.secondaryText])
        let size = caption.size()
        let x = (bounds.width - captionWidth) / 2
        caption.draw(at: NSPoint(x: x, y: 63))
        if group.dialog != nil {
            // 대화상자를 여는 표시
            let at = NSPoint(x: x + size.width + 5, y: 66.5)
            let path = NSBezierPath()
            path.move(to: at); path.line(to: NSPoint(x: at.x + 5, y: at.y + 5))
            path.move(to: NSPoint(x: at.x + 1, y: at.y + 5)); path.line(to: NSPoint(x: at.x + 5, y: at.y + 5)); path.line(to: NSPoint(x: at.x + 5, y: at.y + 1))
            path.lineWidth = 1
            Palette.secondaryText.setStroke()
            path.stroke()
        }
    }

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        if level < 2, point.y > 60, let dialog = group.dialog { host.perform(dialog) } else { super.mouseDown(with: event) }
    }
}

/// 묶음의 내용을 한 단계에 맞춰 늘어놓은 것. 크기는 만들 때 정해진다.
@MainActor
final class RibbonContent: NSView {
    private static let rowGap: CGFloat = 4

    init(_ group: RibbonLayout.Group, level: Int, controls: ControlSet, host: CommandHost, openAll: @escaping @MainActor (NSView) -> Void) {
        super.init(frame: .zero)
        var x: CGFloat = 0
        func place(_ view: NSView, y: CGFloat = 0) {
            view.translatesAutoresizingMaskIntoConstraints = true
            let size = view.intrinsicContentSize.width > 0 ? view.intrinsicContentSize : view.frame.size
            view.frame = CGRect(origin: NSPoint(x: x, y: y), size: size)
            addSubview(view)
        }
        if level == 2 {
            let button = ToolButton(group.title, icon: group.icon, look: .large, act: openAll)
            button.opensMenu = true
            place(button)
            setFrameSize(button.frame.size)
            return
        }
        for (index, block) in Self.packed(group.blocks, level: level).enumerated() {
            if index > 0 { x += 4 }
            switch block {
            case .large(let id, let short):
                let view = controls.button(id, .large, short: short)
                place(view)
                x += view.frame.width
            case .split(let id, let menu):
                let view = controls.menuButton(id, menu)
                place(view)
                x += view.frame.width
            case .styles:
                let view = StyleGallery(count: level == 0 ? 4 : 2, controls: controls, host: host)
                place(view)
                x += view.frame.width
            case .rows(let first, let second):
                let start = x
                var widest = x
                let hidesSome = level == 1 && (first + second).contains { if case .optional = $0 { true } else { false } }
                let names = level == 0 ? Self.nameWidths(first, second) : []
                for (line, cells) in [first, second].enumerated() {
                    x = start
                    let y = CGFloat(line) * (Height.control + Self.rowGap)
                    for (column, cell) in cells.enumerated() {
                        let view: NSView
                        switch cell {
                        case .gap: x += 6; continue
                        case .icon(let id): view = controls.button(id, .icon)
                        case .named(let id): view = controls.button(id, level == 0 ? .named : .icon)
                        case .optional where level == 1: continue
                        case .field(let field), .optional(let field): view = controls.field(field)
                        }
                        place(view, y: y)
                        x += (names.indices.contains(column) ? names[column] : view.frame.width) + (view is ToolButton ? 2 : 4)
                    }
                    if hidesSome, line == 1 {
                        let more = ToolButton("더 보기", icon: .symbol("ellipsis"), act: openAll)
                        more.toolTip = "장평과 자간"
                        place(more, y: y)
                        x += more.frame.width + 2
                    }
                    widest = max(widest, x - 2)
                }
                x = widest
            }
        }
        setFrameSize(NSSize(width: x, height: Height.large))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    /// 두 줄이 모두 이름 있는 단추면 위아래의 왼쪽을 맞춘다. 칸마다 넓은 쪽의 폭이다.
    private static func nameWidths(_ first: [RibbonLayout.Cell], _ second: [RibbonLayout.Cell]) -> [CGFloat] {
        let widths = [first, second].map { row in
            row.compactMap { cell -> CGFloat? in
                guard case .named(let id) = cell else { return nil }
                return ToolButton(CommandTable[id].name, icon: CommandTable[id].icon, look: .named) { _ in }.frame.width
            }
        }
        guard widths[0].count == first.count, widths[1].count == second.count else { return [] }
        return (0..<max(first.count, second.count)).map { index in widths.compactMap { $0.indices.contains(index) ? $0[index] : nil }.max() ?? 0 }
    }

    /// 한 단계 접으면 첫 큰 단추만 남기고, 이어지는 큰 단추들은 두 줄의 작은 그림으로 모은다.
    private static func packed(_ blocks: [RibbonLayout.Block], level: Int) -> [RibbonLayout.Block] {
        guard level == 1 else { return blocks }
        var out: [RibbonLayout.Block] = []
        var small: [RibbonLayout.Cell] = []
        func flush() {
            guard !small.isEmpty else { return }
            let half = (small.count + 1) / 2
            out.append(.rows(Array(small.prefix(half)), Array(small.dropFirst(half))))
            small = []
        }
        for (index, block) in blocks.enumerated() {
            if case .large(let id, _) = block, index > 0 { small.append(.icon(id)) } else { flush(); out.append(block) }
        }
        flush()
        return out
    }
}
