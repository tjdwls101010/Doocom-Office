import AppKit
import DesignSystem

/// 명령의 이름과 단축키를 메뉴의 차례로 늘어놓은 표. 도움말과 설정이 함께 쓴다.
@MainActor
final class CommandList: NSView, NSTableViewDataSource, NSTableViewDelegate {
    private enum Line { case head(String), command(Command) }

    private var lines: [Line] = []
    private var query = ""
    private let table = NSTableView()
    private let empty = Label("찾는 기능이 없습니다", Typeface.body, Palette.secondaryText)
    var keymap: Keymap { didSet { reload() } }
    var onSelect: (Command?) -> Void = { _ in }

    init(keymap: Keymap) {
        self.keymap = keymap
        super.init(frame: .zero)
        for (name, width) in [("name", 210.0), ("place", 130), ("keys", 170)] {
            let own = NSTableColumn(identifier: .init(name))
            own.width = width
            table.addTableColumn(own)
        }
        (table.headerView, table.rowHeight, table.backgroundColor, table.style, table.intercellSpacing) = (nil, 26, .clear, .plain, NSSize(width: 0, height: 0))
        (table.dataSource, table.delegate) = (self, self)
        table.setAccessibilityLabel("기능과 단축키")
        let scroll = NSScrollView()
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (table, true, false, true)
        scroll.pin(to: self)
        empty.translatesAutoresizingMaskIntoConstraints = false
        addSubview(empty)
        NSLayoutConstraint.activate([empty.centerXAnchor.constraint(equalTo: centerXAnchor), empty.topAnchor.constraint(equalTo: topAnchor, constant: 40)])
        reload()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func search(_ text: String) {
        query = text
        reload()
    }

    var selected: Command? {
        guard lines.indices.contains(table.selectedRow), case .command(let own) = lines[table.selectedRow] else { return nil }
        return own
    }

    private func reload() {
        let kept = selected?.id
        if query.trimmingCharacters(in: .whitespaces).isEmpty {
            lines = MenuName.allCases.flatMap { name -> [Line] in
                let own = CommandTable.all.filter { $0.menu.menu == name }
                return own.isEmpty ? [] : [.head(name.rawValue)] + own.map { .command($0) }
            }
        } else {
            lines = CommandSearch.find(query, in: CommandTable.all).map { .command($0.command) }
        }
        empty.isHidden = !lines.isEmpty
        table.reloadData()
        if let index = lines.firstIndex(where: { if case .command(let own) = $0 { own.id == kept } else { false } }) { table.selectRowIndexes([index], byExtendingSelection: false) }
    }

    func numberOfRows(in tableView: NSTableView) -> Int { lines.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow() }
    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool { if case .command = lines[row] { true } else { false } }
    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat { if case .head = lines[row] { 32 } else { 26 } }
    func tableViewSelectionDidChange(_ notification: Notification) { onSelect(selected) }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        let label: Label
        switch (lines[index], tableColumn?.identifier.rawValue) {
        case (.head(let name), "name"): label = Label(name, Typeface.strong)
        case (.head, _): return nil
        case (.command(let own), "name"): label = Label(own.name)
        case (.command(let own), "place"): label = Label(own.menu.submenu ?? own.menu.menu.rawValue, Typeface.body, Palette.secondaryText)
        case (.command(let own), _): label = Label(keymap.shortcuts(of: own.id).map { $0.text + ($0.inCells ? " (셀 블록)" : "") }.joined(separator: ",  "), Typeface.body, Palette.secondaryText)
        }
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let holder = row([label, spacer()])
        holder.edgeInsets = NSEdgeInsets(top: 0, left: tableColumn?.identifier.rawValue == "name" ? 18 : 4, bottom: 0, right: 0)
        return holder
    }
}
