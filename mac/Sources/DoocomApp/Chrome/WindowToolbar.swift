import AppKit
import DesignSystem

/// 제목 막대의 도구. 리본 구성에서는 되돌리기와 ⌘K만, 간결 구성에서는 넣기 단추까지 둔다.
@MainActor
final class WindowToolbar: NSObject, NSToolbarDelegate {
    private static let search = NSToolbarItem.Identifier("search")
    private static let insert = NSToolbarItem.Identifier("insert")
    /// 이보다 좁으면 넣기 단추의 이름을 숨긴다. 그래야 문서의 제목이 잘리지 않는다.
    private static let roomForNames: CGFloat = 1160
    /// 이보다 좁으면 공유 단추를 뺀다.
    private static let roomForSharing: CGFloat = 760
    private static let compact: [CommandID] = ["table.create", "insert.picture", "insert.textbox", "insert.footnote", "insert.click-here", "page.break.page"]
    private static let leading: [CommandID] = ["view.sidebar", "edit.undo", "edit.redo"]
    private static let short: [CommandID: String] = ["table.create": "표"]

    private weak var host: CommandHost?
    private let controls: ControlSet
    private let layout: ChromeLayout
    private lazy var tools = InsertTools(controls, Self.compact, short: Self.short)
    let toolbar: NSToolbar
    private weak var search: PaletteButton?

    private let hasAssistant: Bool

    init(host: CommandHost, layout: ChromeLayout, hasAssistant: Bool = false) {
        (self.host, self.layout, self.hasAssistant) = (host, layout, hasAssistant)
        controls = ControlSet(host: host)
        // 이름이 같은 도구 막대끼리는 시스템이 항목을 함께 바꾼다. 한 창을 좁혀 단추를 빼면 넓은 창에서도 사라진다.
        toolbar = NSToolbar(identifier: "document.\(layout.rawValue).\(UUID().uuidString)")
        super.init()
        toolbar.delegate = self
        toolbar.displayMode = .iconOnly
        toolbar.allowsUserCustomization = false
    }

    /// 이 기능의 단추. 좁아서 `»`로 밀려났으면 없다.
    func button(_ command: CommandID) -> NSView? { toolbar.visibleItems?.first { $0.itemIdentifier == Self.id(command) }?.view }

    func update(_ state: DocumentState) {
        controls.update(state)
        (button("view.assist") as? ToolButton)?.hasNews = state.assist.hasNews
    }

    func fit(width: CGFloat) {
        // 검색 칸이 넓은 채면 다시 실행과 속성 패널까지 `»`로 밀려난다.
        search?.shrinks = width < Self.roomForSharing
        if layout == .compact { tools.showsNames = width >= Self.roomForNames }
        // 좁은 창에서 공유까지 두면 `»`가 생기고 다시 실행과 속성 패널이 그 안으로 밀려난다. 공유는 파일 메뉴와 ⌘K에 있다.
        let share = Self.id("file.share")
        let index = toolbar.items.firstIndex { $0.itemIdentifier == share }
        if let index, width < Self.roomForSharing { toolbar.removeItem(at: index) }
        if index == nil, width >= Self.roomForSharing, let inspector = toolbar.items.firstIndex(where: { $0.itemIdentifier == Self.id("view.inspector") }) { toolbar.insertItem(withItemIdentifier: share, at: inspector) }
    }

    private static func id(_ command: CommandID) -> NSToolbarItem.Identifier { .init(command.name) }

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        let middle = layout == .compact ? [Self.insert, .flexibleSpace] : []
        return Self.leading.map(Self.id) + [.flexibleSpace] + middle + [Self.search, Self.id("file.share"), Self.id("view.inspector")] + (hasAssistant ? [Self.id("view.assist")] : [])
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] { toolbarDefaultItemIdentifiers(toolbar) }

    func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier, willBeInsertedIntoToolbar flag: Bool) -> NSToolbarItem? {
        let item = make(id)
        // macOS 26이 씌우는 유리 판을 뺀다. 단추가 저마다 켜짐과 눌림을 보인다. `view`를 넣으면 다시 켜지므로 마지막에 한다.
        item.isBordered = false
        return item
    }

    private func make(_ id: NSToolbarItem.Identifier) -> NSToolbarItem {
        let item = NSToolbarItem(itemIdentifier: id)
        if id == Self.search {
            let own = PaletteButton { [weak self] in self?.host?.perform("view.palette") }
            search = own
            item.view = own
            item.label = CommandTable["view.palette"].name
            item.visibilityPriority = .high
            return item
        }
        if id == Self.insert {
            item.view = tools
            item.label = "넣기"
            // 폭이 모자라 `»`로 밀려났을 때 보일 항목
            let more = NSMenuItem(title: item.label, action: nil, keyEquivalent: "")
            more.submenu = NSMenu(title: item.label)
            if let host { Self.compact.forEach { more.submenu?.addItem(MainMenu.item(CommandTable[$0], keymap: host.keymap)) } }
            item.menuFormRepresentation = more
            item.visibilityPriority = .low
            return item
        }
        let command = CommandTable[CommandID(id.rawValue)]
        item.view = controls.button(command.id)
        item.label = command.name
        if command.id == "file.share" { item.visibilityPriority = .low }
        // 창의 제목보다 앞에 온다.
        item.isNavigational = Self.leading.contains(command.id)
        item.menuFormRepresentation = host.map { MainMenu.item(command, keymap: $0.keymap) }
        return item
    }
}

/// 간결 구성의 넣기 단추들. 이름을 보일 때와 숨길 때의 두 벌을 두고 하나만 보인다.
@MainActor
private final class InsertTools: NSView {
    private let named: NSStackView
    private let bare: NSStackView
    private lazy var width = widthAnchor.constraint(equalToConstant: named.fittingSize.width)

    init(_ controls: ControlSet, _ ids: [CommandID], short: [CommandID: String]) {
        named = row(ids.map { controls.button($0, .named, short: short[$0]) }, spacing: Space.tiny)
        bare = row(ids.map { controls.button($0) }, spacing: Space.tiny)
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        for stack in [named, bare] {
            stack.translatesAutoresizingMaskIntoConstraints = false
            addSubview(stack)
            NSLayoutConstraint.activate([stack.leadingAnchor.constraint(equalTo: leadingAnchor), stack.centerYAnchor.constraint(equalTo: centerYAnchor)])
        }
        NSLayoutConstraint.activate([width, heightAnchor.constraint(equalToConstant: Height.control)])
        bare.isHidden = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    var showsNames = true {
        didSet {
            guard showsNames != oldValue else { return }
            (named.isHidden, bare.isHidden) = (!showsNames, showsNames)
            width.constant = (showsNames ? named : bare).fittingSize.width
        }
    }
}

/// 찾기 칸처럼 생긴 단추. 누르면 ⌘K 판이 열린다.
@MainActor
final class PaletteButton: NSButton {
    private let act: () -> Void
    private static let narrow: CGFloat = 104
    private lazy var wide = widthAnchor.constraint(equalToConstant: 208)
    /// 좁은 창에서는 "검색"만 남긴다.
    var shrinks = false {
        didSet {
            guard shrinks != oldValue else { return }
            wide.constant = shrinks ? Self.narrow : 208
            needsDisplay = true
        }
    }

    init(act: @escaping () -> Void) {
        self.act = act
        super.init(frame: CGRect(x: 0, y: 0, width: 208, height: Height.control))
        title = CommandTable["view.palette"].name
        isBordered = false
        refusesFirstResponder = true
        target = self
        action = #selector(pressed)
        toolTip = "모든 기능 검색  ⌘K"
        translatesAutoresizingMaskIntoConstraints = false
        heightAnchor.constraint(equalToConstant: Height.control).isActive = true
        wide.priority = .defaultHigh
        NSLayoutConstraint.activate([wide, widthAnchor.constraint(greaterThanOrEqualToConstant: Self.narrow)])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: 104, height: Height.control) }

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
        // 좁으면 짧은 이름만 남긴다.
        ((bounds.width < 168 ? "검색" : title) as NSString).draw(at: NSPoint(x: 28, y: 4), withAttributes: look)
        let key = NSAttributedString(string: "⌘K", attributes: look)
        key.draw(at: NSPoint(x: bounds.maxX - key.size().width - 9, y: 4))
    }
}
