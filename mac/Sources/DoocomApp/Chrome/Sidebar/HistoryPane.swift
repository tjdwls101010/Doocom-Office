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
        (table as? HistoryTable)?.menuOf = { [weak self] in self?.menu($0) }
        (table as? HistoryTable)?.onPress = { [weak self] row in
            guard let self, case .step(let own) = self.rows[row], !own.isNow else { return }
            self.source?.dropTyping()
        }
    }

    /// 달라진 것이 있을 때만 다시 읽는다. 지금 있는 줄이 보이게 따라간다.
    func reload() {
        guard let source else { return }
        guard source.isEditable else { return explain("편집할 수 없는 문서라 기록이 없습니다.") }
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
        let compared = own.isNow ? nil : self.compared(.step(own.id), own)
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
        if let compared { stack.setAccessibilityCustomActions([Self.spoken(compared)]) }
        stack.setAccessibilityElement(true)
        stack.setAccessibilityRole(.staticText)
        stack.setAccessibilityLabel([Self.name(own), words, page.stringValue, own.isNow ? "지금" : own.isUndone ? "되돌린 작업" : ""].filter { !$0.isEmpty }.joined(separator: ", "))
        return hovering(stack, compared, hides: page)
    }

    /// 저장한 자리의 선
    private func divider(_ at: Date) -> NSView {
        let text = Label("\(Self.time(at)) 저장", Typeface.label, Palette.secondaryText)
        let (left, right) = (Hairline(), Hairline())
        let line = row([left, text, right], spacing: Space.small)
        left.widthAnchor.constraint(equalTo: right.widthAnchor).isActive = true
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.large)
        return hovering(line, compared(.saved, nil, at))
    }

    /// 견주기 시작하는 일. 줄의 단추와 오른쪽 단추의 메뉴가 함께 쓴다.
    private func compared(_ past: EngineSession.Past, _ own: HistoryStep?, _ saved: Date? = nil) -> () -> Void {
        let name = saved.map { "\(Self.time($0)) 저장 시점" } ?? own.map { $0.kind == .done ? "\(Self.time($0.at)) 시점" : Self.name($0) } ?? ""
        return { [weak self] in self?.source?.compare(with: past, named: name) }
    }

    private static let compareTitle = "이 시점과 비교"
    private static func spoken(_ act: @escaping () -> Void) -> NSAccessibilityCustomAction { NSAccessibilityCustomAction(name: compareTitle) { act(); return true } }

    private func menu(_ index: Int) -> NSMenu? {
        let act: () -> Void
        switch rows[index] {
        case .step(let own) where !own.isNow: act = compared(.step(own.id), own)
        case .saved(let at): act = compared(.saved, nil, at)
        case .step, .dropped: return nil
        }
        let menu = NSMenu()
        menu.addItem(ActItem(Self.compareTitle, act))
        return menu
    }

    /// 마우스가 줄에 있을 때만 끝에 비교 단추를 보인다. 줄마다 늘 보이면 목록이 단추로 찬다. `hides`는 그 자리에 있던 것이다.
    private func hovering(_ view: NSView, _ act: (() -> Void)?, hides: NSView? = nil) -> NSView {
        guard let act else { return view }
        let button = ToolButton(Self.compareTitle, icon: .symbol("plus.forwardslash.minus")) { _ in act() }
        button.toolTip = Self.compareTitle
        return HoverRow(view, button, hides: hides)
    }

    private func dropped(_ own: DroppedWork) -> NSView {
        let text = Label("삭제된 작업 \(own.count)개 · \(Self.time(own.at))", Typeface.label, Palette.secondaryText)
        text.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let back = ToolButton("복구", icon: nil, look: .menu) { [weak self] _ in self?.source?.restoreDropped(own.id) }
        back.toolTip = "작업이 삭제되기 직전의 문서로 복구합니다. 다시 되돌릴 수 있습니다"
        let line = row([text, spacer(), back])
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large, bottom: 0, right: Space.small)
        return line
    }

    static func name(_ own: HistoryStep) -> String {
        switch own.kind {
        case .opened: "문서를 연 시점"
        case .oldest: "가장 오래된 시점"
        case .done: own.name
        }
    }

    static func words(_ own: HistoryDetail) -> String {
        guard own.kind != .object else { return own.text.isEmpty ? "지움: \(Dialogs.objectNames[own.was] ?? "")" : Dialogs.objectNames[own.text] ?? "" }
        return own.text.isEmpty && !own.was.isEmpty ? "지움: \(own.was)" : own.text
    }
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
    var menuOf: (Int) -> NSMenu? = { _ in nil }
    override func menu(for event: NSEvent) -> NSMenu? {
        let row = row(at: convert(event.locationInWindow, from: nil))
        return row >= 0 ? menuOf(row) : nil
    }
    override func mouseDown(with event: NSEvent) {
        let row = row(at: convert(event.locationInWindow, from: nil))
        if row >= 0 { onPress(row) }
        super.mouseDown(with: event)
    }
}

/// 마우스가 있는 동안에만 끝의 단추가 보이는 줄
@MainActor
private final class HoverRow: NSView {
    private let button: ToolButton
    private weak var replaced: NSView?

    init(_ content: NSView, _ button: ToolButton, hides: NSView?) {
        (self.button, replaced) = (button, hides)
        super.init(frame: .zero)
        content.pin(to: self)
        button.translatesAutoresizingMaskIntoConstraints = false
        button.isHidden = true
        addSubview(button)
        NSLayoutConstraint.activate([button.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.small), button.centerYAnchor.constraint(equalTo: hides?.centerYAnchor ?? centerYAnchor)])
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private func show(_ isOver: Bool) {
        button.isHidden = !isOver
        replaced?.alphaValue = isOver ? 0 : 1
    }
    override func mouseEntered(with event: NSEvent) { show(true) }
    override func mouseExited(with event: NSEvent) { show(false) }
}

/// 누르면 일을 하는 메뉴 항목
@MainActor
final class ActItem: NSMenuItem {
    private let act: () -> Void
    init(_ title: String, _ act: @escaping () -> Void) {
        self.act = act
        super.init(title: title, action: #selector(press), keyEquivalent: "")
        target = self
    }

    @available(*, unavailable)
    required init(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }
    @objc private func press() { act() }
}
