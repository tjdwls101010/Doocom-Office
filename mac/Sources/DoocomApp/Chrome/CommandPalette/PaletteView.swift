import AppKit
import DesignSystem

/// ⌘K: 모든 기능을 찾아 바로 실행한다.
@MainActor
final class PaletteView: NSView, NSTableViewDataSource, NSTableViewDelegate {
    private static let width: CGFloat = 580
    private static let line: CGFloat = 32
    /// 목록의 위(찾는 칸)와 아래(안내)가 차지하는 높이
    private static let around: CGFloat = 12 + Height.control + 8 + 32
    /// 이 자리에 들어가는 크기. 목록은 늘 줄 높이의 배수로 끝난다. 줄이 반쯤 잘리면 고장 난 것처럼 보인다.
    static func size(in room: CGSize) -> CGSize {
        let lines = min(11, max(1, ((room.height - around) / line).rounded(.down)))
        return CGSize(width: min(width, room.width), height: around + lines * line)
    }

    private let host: CommandHost
    private let close: @MainActor () -> Void
    private var results: [Command] = []
    private let table = NSTableView()
    private let empty = Label("검색 결과가 없습니다. 다른 이름이나 초성으로 검색해 보세요.", Typeface.body, Palette.secondaryText)
    private(set) lazy var box = TextBox("모든 기능 검색", placeholder: "기능 이름, 초성(ㅈㄱ), 영어로 검색", icon: .symbol("magnifyingglass")) { [weak self] in self?.search($0) }
    /// 아무것도 치지 않았을 때 보일 것. 사무 문서에서 자주 찾는 차례다.
    private static let usual: [CommandID] = [
        "char.shape", "para.shape", "style.dialog", "table.create", "insert.picture", "page.setup", "page.number", "page.header-footer", "insert.footnote", "edit.replace", "file.pdf", "help.shortcuts",
    ]

    init(host: CommandHost, close: @escaping @MainActor () -> Void) {
        (self.host, self.close) = (host, close)
        super.init(frame: CGRect(origin: .zero, size: Self.size(in: CGSize(width: Self.width, height: 1000))))
        wantsLayer = true
        shadow = NSShadow()
        layer?.shadowOpacity = 0.3
        layer?.shadowRadius = 24
        layer?.shadowOffset = CGSize(width: 0, height: -8)
        box.onKey = { [weak self] in self?.key($0) ?? false }
        table.addTableColumn(NSTableColumn(identifier: .init("only")))
        (table.headerView, table.backgroundColor, table.style, table.rowHeight, table.intercellSpacing) = (nil, .clear, .plain, Self.line, .zero)
        (table.dataSource, table.delegate, table.target, table.refusesFirstResponder) = (self, self, self, true)
        table.action = #selector(clicked)
        table.setAccessibilityLabel("찾은 기능")
        let scroll = NSScrollView()
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (table, true, false, true)
        let foot = Label("↩ 실행    ↑↓ 옮기기    ⎋ 닫기", Typeface.label, Palette.secondaryText)
        for view in [box, scroll, foot, empty] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            box.topAnchor.constraint(equalTo: topAnchor, constant: Space.medium), box.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.medium), box.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.medium),
            scroll.topAnchor.constraint(equalTo: box.bottomAnchor, constant: 8), scroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.tiny),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.tiny), scroll.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -32),
            foot.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.huge), foot.centerYAnchor.constraint(equalTo: bottomAnchor, constant: -Space.large),
            empty.centerXAnchor.constraint(equalTo: centerXAnchor), empty.topAnchor.constraint(equalTo: box.bottomAnchor, constant: 48),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("모든 기능 검색")
        search("")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.panel, yRadius: Radius.panel)
        Palette.panel.setFill()
        shape.fill()
        Palette.fieldBorder.setStroke()
        shape.stroke()
        Palette.hairline.setFill()
        CGRect(x: 0, y: bounds.maxY - 32, width: bounds.width, height: 1).fill()
    }

    /// 뒤의 문서가 눌리지 않게 한다.
    override func mouseDown(with event: NSEvent) {}

    func search(_ text: String) {
        if box.text != text { box.text = text }
        results = text.trimmingCharacters(in: .whitespaces).isEmpty ? Self.usual.map { CommandTable[$0] } : CommandSearch.find(text, in: CommandTable.all, name: name).map(\.command)
        table.reloadData()
        empty.isHidden = !results.isEmpty
        if !results.isEmpty { table.selectRowIndexes([0], byExtendingSelection: false); table.scrollRowToVisible(0) }
        tellRow(count: true)
    }

    /// 초점은 찾는 칸에 있어, 고른 줄이 바뀐 것은 말하지 않으면 모른다.
    private func tellRow(count: Bool = false) {
        guard results.indices.contains(table.selectedRow) else { return Announcer.say(results.isEmpty ? empty.stringValue : nil, from: self) }
        Announcer.say((count ? "\(results.count)개, " : "") + spoken(results[table.selectedRow]), from: self)
    }

    private func name(_ command: Command) -> String { command.name(in: host.state) }
    private func keys(_ command: Command) -> String { host.keymap.shortcuts(of: command.id).prefix(2).map { $0.fullText }.joined(separator: ", ") }

    /// 이름, 쓸 수 없는 까닭, 단축키
    private func spoken(_ command: Command) -> String { [name(command), command.unavailable(in: host.state), keys(command)].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ") }

    private func key(_ selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.moveDown(_:)): move(1)
        case #selector(NSResponder.moveUp(_:)): move(-1)
        case #selector(NSResponder.insertNewline(_:)): run(table.selectedRow)
        case #selector(NSResponder.cancelOperation(_:)): close()
        default: return false
        }
        return true
    }

    private func move(_ by: Int) {
        guard !results.isEmpty else { return }
        let row = (table.selectedRow + by + results.count) % results.count
        table.selectRowIndexes([row], byExtendingSelection: false)
        table.scrollRowToVisible(row)
        tellRow()
    }

    @objc private func clicked() { run(table.clickedRow) }

    /// 지금 쓸 수 없는 것은 실행하지 않는다. 이유는 이미 그 줄에 보인다.
    private func run(_ index: Int) {
        guard results.indices.contains(index) else { return }
        guard results[index].unavailable(in: host.state) == nil else {
            tellRow()
            return NSSound.beep()
        }
        // 먼저 닫아야 초점이 본문으로 돌아가고, 기능이 본문에서 실행된다.
        close()
        host.perform(results[index].id)
    }

    func numberOfRows(in tableView: NSTableView) -> Int { results.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow() }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        let command = results[index]
        let reason = command.unavailable(in: host.state)
        let icon = NSImageView(image: command.icon?.image(points: 13) ?? NSImage())
        icon.contentTintColor = reason == nil ? Palette.text : Palette.disabledText
        icon.fixed(width: 22, height: 20)
        let name = Label(name(command), Typeface.body, reason == nil ? Palette.text : Palette.secondaryText)
        let place = Label(command.menu.path, Typeface.label, Palette.secondaryText)
        let note = reason.map { [Label($0, Typeface.label, Palette.secondaryText)] } ?? []
        note.first?.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let keys = keys(command)
        let line = row([icon, name, place, spacer()] + note + (keys.isEmpty ? [] : [Label(keys, Typeface.body, Palette.secondaryText)]), spacing: Space.small)
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.large)
        line.setAccessibilityLabel(spoken(command))
        return line
    }
}
