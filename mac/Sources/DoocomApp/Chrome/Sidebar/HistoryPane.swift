import AppKit
import DesignSystem
import DoocomKit

/// 열어 둔 동안 한 일의 목록. 누르면 그때의 문서로 간다. 디스크에는 남기지 않는다.
///
/// 줄의 자세한 말(쪽, 바뀐 글)은 보이는 줄만 그때 묻는다. 처음부터 다 물으면 긴 기록에서 목록을 열 때마다 멈춘다.
@MainActor
final class HistoryPane: SidebarList {
    enum Row: Equatable {
        case step(HistoryStep)
        /// 바로 위의 줄까지 한 채로 저장했다.
        case saved(Date)
        case dropped(DroppedWork)
    }

    private weak var source: SidebarSource?
    private(set) var rows: [Row] = []
    private var version: UInt64?

    init(source: SidebarSource) {
        self.source = source
        super.init("기록", table: HistoryTable())
        (table as? HistoryTable)?.onPress = { [weak self] row in
            guard let self, case .step(let own) = self.rows[row], !own.isNow else { return }
            self.source?.dropTyping()
        }
    }

    /// 달라진 것이 있을 때만 다시 읽는다. 지금 있는 줄이 보이게 따라간다.
    func reload() {
        guard let source else { return }
        guard source.isEditable else { return explain("고칠 수 없는 문서라 남는 기록이 없습니다.") }
        explain(nil)
        guard version != source.historyVersion else { return }
        version = source.historyVersion
        let own = source.history
        rows = own.steps.flatMap { step in [.step(step)] + (step.saved.map { [.saved($0)] } ?? []) } + own.dropped.map(Row.dropped)
        table.reloadData()
        showNow()
    }

    private func showNow() { show(row: rows.firstIndex { if case .step(let own) = $0 { own.isNow } else { false } }) }

    override var count: Int { rows.count }

    override func rowHeight(_ index: Int) -> CGFloat {
        switch rows[index] {
        case .step(let own): own.kind == .done ? 40 : 28
        case .saved: 24
        case .dropped: 28
        }
    }

    /// 버린 작업은 화살표로만 고른다. 누르는 것은 그 줄의 단추다.
    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool {
        switch rows[row] {
        case .step: true
        case .saved: false
        case .dropped: NSApplication.shared.currentEvent?.type != .leftMouseDown
        }
    }

    override func cell(_ index: Int) -> NSView {
        switch rows[index] {
        case .step(let own): step(own)
        case .saved(let at): divider(at)
        case .dropped(let own): dropped(own)
        }
    }

    private func step(_ own: HistoryStep) -> NSView {
        let detail = own.kind == .done ? source?.historyDetail(own.id) : nil
        let (main, faint) = own.isUndone ? (Palette.disabledText, Palette.disabledText) : (Palette.text, Palette.secondaryText)
        let name = Label(Self.name(own), own.isNow ? Typeface.strong : Typeface.body, main)
        let page = Label(detail?.page.map { "\($0)쪽" } ?? (own.kind == .done ? "" : Self.time(own.at)), Typeface.digits, faint)
        let first = row([name, spacer(), page])
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        var lines: [NSView] = [first]
        var words = ""
        if own.kind == .done {
            words = detail.map(Self.words) ?? ""
            let text = Label(words.isEmpty ? Self.time(own.at) : words, Typeface.label, faint)
            text.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            lines.append(text)
        }
        let stack = column(lines, spacing: 1)
        first.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -Space.large * 2).isActive = true
        stack.edgeInsets = NSEdgeInsets(top: 4, left: Space.large, bottom: 4, right: Space.large)
        stack.toolTip = [Self.name(own), words, Self.time(own.at)].filter { !$0.isEmpty }.joined(separator: "\n")
        stack.setAccessibilityElement(true)
        stack.setAccessibilityRole(.staticText)
        stack.setAccessibilityLabel([Self.name(own), words, page.stringValue, own.isNow ? "지금" : own.isUndone ? "되돌린 것" : ""].filter { !$0.isEmpty }.joined(separator: ", "))
        return stack
    }

    /// 저장한 자리의 선
    private func divider(_ at: Date) -> NSView {
        let text = Label("\(Self.time(at)) 저장", Typeface.label, Palette.secondaryText)
        let (left, right) = (Hairline(), Hairline())
        let line = row([left, text, right], spacing: Space.small)
        left.widthAnchor.constraint(equalTo: right.widthAnchor).isActive = true
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.large)
        return line
    }

    private func dropped(_ own: DroppedWork) -> NSView {
        let text = Label("버린 작업 \(own.count)개 · \(Self.time(own.at))", Typeface.label, Palette.secondaryText)
        text.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let back = ToolButton("되살리기", icon: nil, look: .menu) { [weak self] _ in self?.source?.restoreDropped(own.id) }
        back.toolTip = "버리기 직전의 문서로 돌아갑니다. 다시 되돌릴 수 있습니다"
        let line = row([text, spacer(), back])
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.small)
        return line
    }

    static func name(_ own: HistoryStep) -> String {
        switch own.kind {
        case .opened: "연 때의 문서"
        case .oldest: "가장 오래된 기록"
        case .done: own.name
        }
    }

    static func words(_ own: HistoryDetail) -> String { own.text.isEmpty ? "" : own.isCut ? "지움: \(own.text)" : own.text }
    static func time(_ at: Date) -> String { at.formatted(Date.FormatStyle(locale: Locale(identifier: "ko_KR")).hour().minute()) }

    override func pick(_ index: Int) {
        guard case .step = rows[index] else { return }
        follow(index)
        source?.returnToDocument()
    }

    override func enter(_ index: Int) {
        if case .dropped(let own) = rows[index] { source?.restoreDropped(own.id) } else { pick(index) }
    }

    override func follow(_ index: Int) {
        guard case .step(let own) = rows[index], let source else { return }
        source.travel(to: own.id)
        // 가지 못했으면(모양 창이 떠 있을 때) 지금 있는 줄로 돌아온다.
        if version == source.historyVersion { showNow() }
    }
}

/// 누르면 본문이나 숫자 칸이 초점을 잃으며 치던 것을 넣는다. 그러면 되돌려 둔 것들이 버려져, 누른 줄로 갈 수 없다. 다른 때로 갈 줄을 누르면 ⌘Z처럼 치던 것을 버린다.
@MainActor
final class HistoryTable: NSTableView {
    var onPress: (Int) -> Void = { _ in }
    override func mouseDown(with event: NSEvent) {
        let row = row(at: convert(event.locationInWindow, from: nil))
        if row >= 0 { onPress(row) }
        super.mouseDown(with: event)
    }
}
