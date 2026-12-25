import AppKit

/// 글꼴 고르기. 누르면 찾을 수 있는 목록이 펼쳐지고, 이름을 그 글꼴로 보인다.
@MainActor
public final class FontField: NSButton {
    private let families: @MainActor () -> [FontList.Family]
    private let change: @MainActor (String) -> Void
    private let width: CGFloat
    private let emptyText: String
    public private(set) var value: String?
    private var popover: NSPopover?

    /// `emptyText`는 값이 없을 때 옅게 보일 말이다.
    public init(_ name: String, width: CGFloat = 148, emptyText: String = "여러 글꼴", families: @escaping @MainActor () -> [FontList.Family], change: @escaping @MainActor (String) -> Void) {
        (self.width, self.emptyText, self.families, self.change) = (width, emptyText, families, change)
        super.init(frame: .zero)
        isBordered = false
        focusRingType = .exterior
        target = self
        action = #selector(open)
        // 그리지는 않지만, 정하지 않으면 "버튼"이라고 읽힌다.
        title = name
        toolTip = name
        setAccessibilityLabel(name)
        setAccessibilityRole(.popUpButton)
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .vertical)
        setFrameSize(intrinsicContentSize)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    public override var intrinsicContentSize: NSSize { NSSize(width: width, height: Height.control) }
    public override var isFlipped: Bool { true }
    /// 리본에서는 본문의 초점을 빼앗지 않는다.
    public var takesFocus = false
    public override var acceptsFirstResponder: Bool { isEnabled && (takesFocus || KeyboardNavigation.reachesButtons) }
    public override var canBecomeKeyView: Bool { acceptsFirstResponder && !isHiddenOrHasHiddenAncestor }

    /// 다른 언어에는 다른 글꼴이 섞여 있는가
    private var hasMore = false
    /// 이 Mac에 없어 대신 그리는 글꼴의 이름
    public private(set) var substitute: String?

    public func show(_ value: String?, andMore: Bool = false, substitute: String? = nil) {
        (self.value, hasMore, self.substitute) = (value, andMore, substitute)
        let missing = substitute.map { "이 Mac에 없는 글꼴입니다. 대신 그리는 글꼴: \($0). 줄과 쪽은 원래 글꼴의 폭으로 나눕니다" }
        toolTip = [title, missing].compactMap { $0 }.joined(separator: "\n")
        setAccessibilityValue(value.map { [hasMore ? "\($0) 외" : $0, missing].compactMap { $0 }.joined(separator: ", ") } ?? "섞임")
        needsDisplay = true
    }

    /// 칸에 보이는 글
    public var text: String { value.map { hasMore ? "\($0) 외" : $0 } ?? (isEnabled ? emptyText : "") }

    public override func draw(_ dirtyRect: NSRect) { FieldFrame.drawChoice(text, isPlaceholder: value == nil, note: substitute == nil ? nil : "대체", in: bounds, isEnabled: isEnabled) }

    public override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    public override var focusRingMaskBounds: NSRect { bounds }

    public func choose(_ value: String) {
        show(value)
        change(value)
    }

    public override func mouseDown(with event: NSEvent) { openOnPress() }

    @objc private func open() {
        let list = FontList(families: families(), selected: value) { [weak self] value in
            self?.popover?.close()
            self?.choose(value)
        }
        let popover = NSPopover()
        popover.behavior = .transient
        popover.contentViewController = NSViewController()
        popover.contentViewController?.view = list
        popover.show(relativeTo: bounds, of: self, preferredEdge: .maxY)
        self.popover = popover
    }
}

/// 글꼴 목록. 문서에 쓰인 것이 앞에 온다.
@MainActor
public final class FontList: NSView, NSTableViewDataSource, NSTableViewDelegate {
    public struct Family: Sendable {
        /// 문서에 적히는 이름
        public let name: String
        /// 이 Mac에 없는 글꼴이면 거짓이다. 자리는 지키지만 다른 글꼴로 보인다.
        public let isInstalled: Bool
        public init(_ name: String, isInstalled: Bool = true) { (self.name, self.isInstalled) = (name, isInstalled) }
    }

    private let families: [Family]
    private var shown: [Family]
    private let choose: @MainActor (String) -> Void
    private let table = NSTableView()

    public init(families: [Family], selected: String?, choose: @escaping @MainActor (String) -> Void) {
        (self.families, shown, self.choose) = (families, families, choose)
        super.init(frame: CGRect(x: 0, y: 0, width: 260, height: 340))
        let search = TextBox("글꼴 찾기", placeholder: "글꼴 찾기", icon: .symbol("magnifyingglass")) { [weak self] in self?.filter($0) }
        search.onKey = { [weak self] in self?.key($0) ?? false }
        table.addTableColumn(NSTableColumn(identifier: .init("name")))
        (table.headerView, table.rowHeight, table.backgroundColor, table.style) = (nil, 28, .clear, .plain)
        (table.dataSource, table.delegate, table.target) = (self, self, self)
        table.action = #selector(pick)
        table.setAccessibilityLabel("글꼴")
        let scroll = NSScrollView()
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground) = (table, true, false)
        addSubview(search)
        scroll.translatesAutoresizingMaskIntoConstraints = false
        addSubview(scroll)
        NSLayoutConstraint.activate([
            widthAnchor.constraint(equalToConstant: 260), heightAnchor.constraint(equalToConstant: 340),
            search.topAnchor.constraint(equalTo: topAnchor, constant: Space.medium), search.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.medium),
            search.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.medium), scroll.topAnchor.constraint(equalTo: search.bottomAnchor, constant: 8),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4), scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -4),
        ])
        if let index = families.firstIndex(where: { $0.name == selected }) {
            table.selectRowIndexes([index], byExtendingSelection: false)
            table.scrollRowToVisible(index)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private func filter(_ text: String) {
        let text = text.replacing(" ", with: "")
        shown = text.isEmpty ? families : families.filter { $0.name.replacing(" ", with: "").localizedCaseInsensitiveContains(text) }
        table.reloadData()
        if !shown.isEmpty { table.selectRowIndexes([0], byExtendingSelection: false) }
        Announcer.say(shown.isEmpty ? "찾는 글꼴이 없습니다" : "\(shown.count)개, \(spoken(table.selectedRow))", from: self)
    }

    private func spoken(_ row: Int) -> String { shown.indices.contains(row) ? shown[row].name + (shown[row].isInstalled ? "" : ", 이 Mac에 없음") : "" }

    private func key(_ selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.moveDown(_:)): move(1)
        case #selector(NSResponder.moveUp(_:)): move(-1)
        case #selector(NSResponder.insertNewline(_:)): pick()
        default: return false
        }
        return true
    }

    private func move(_ by: Int) {
        guard !shown.isEmpty else { return }
        let row = min(max(table.selectedRow + by, 0), shown.count - 1)
        table.selectRowIndexes([row], byExtendingSelection: false)
        table.scrollRowToVisible(row)
        Announcer.say(spoken(row), from: self)
    }

    @objc private func pick() { if shown.indices.contains(table.selectedRow) { choose(shown[table.selectedRow].name) } }

    public func numberOfRows(in tableView: NSTableView) -> Int { shown.count }

    public func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        let family = shown[index]
        let own = family.isInstalled ? NSFont(name: family.name, size: 14) ?? NSFontManager.shared.font(withFamily: family.name, traits: [], weight: 5, size: 14) : nil
        let name = Label(family.name, own ?? Typeface.body)
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let note = family.isInstalled ? [] : [Label("이 Mac에 없음", Typeface.caption, Palette.secondaryText)]
        let line = row([name, spacer()] + note)
        line.edgeInsets = NSEdgeInsets(top: 0, left: 8, bottom: 0, right: 8)
        return line
    }
}
