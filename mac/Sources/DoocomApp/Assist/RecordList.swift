import AppKit
import DesignSystem

/// 지난 대화의 목록. 시계 단추에 붙는 작은 창 안에 있다. 비어 있으면 이 문서의 것만, 찾는 말을 치면 모든 문서의 것이 보인다.
@MainActor
final class RecordList: NSView, NSTableViewDataSource, NSTableViewDelegate {
    private enum Line: Equatable {
        case head(String), hit(RecordHit)
    }

    private let find: (String) -> [RecordHit]
    private let table = RecordTable()
    private lazy var search = TextBox("지난 대화 검색", placeholder: "모든 문서의 대화에서 검색", icon: .symbol("magnifyingglass")) { [weak self] _ in self?.renew(isNewQuery: true) }
    private let nothing = Label("", Typeface.body, Palette.secondaryText, wraps: true)
    /// 고를 수 없는 까닭이나 하지 못한 일
    private let note = Label("", Typeface.label, Palette.secondaryText, wraps: true)
    private var told: String?
    private var lines: [Line] = []

    var onOpen: (RecordHit) -> Void = { _ in }
    var onDelete: (RecordHit) -> Void = { _ in }
    var onClose: () -> Void = {}
    /// 지금 고를 수 없는 까닭
    var trouble: () -> String? = { nil }
    /// 아직 뒤에서 읽고 있어, 찾은 것이 다가 아닌가
    var isPartial: () -> Bool = { false }
    var first: NSView { search.input }

    /// `tallest`보다 길면 안에서 굴린다. 높이는 열 때 정해, 치는 동안 창이 출렁이지 않는다.
    init(width: CGFloat, tallest: CGFloat, find: @escaping (String) -> [RecordHit]) {
        self.find = find
        super.init(frame: .zero)
        lines = Self.lines(find(""), isSearching: false)
        search.onKey = { [weak self] in self?.key($0) ?? false }
        (table.dataSource, table.delegate, table.target, table.action) = (self, self, self, #selector(clicked))
        table.onKey = { [weak self] in self?.press($0) ?? false }
        let scroll = NSScrollView()
        (scroll.documentView, scroll.drawsBackground, scroll.hasVerticalScroller, scroll.autohidesScrollers, scroll.scrollerStyle) = (table, false, true, true, .overlay)
        for own in [nothing, note] { own.preferredMaxLayoutWidth = width - Space.medium * 2 }
        let stack = column([search, note, nothing, scroll], spacing: Space.small)
        stack.pin(to: self, insets: NSEdgeInsets(top: Space.medium, left: Space.small, bottom: Space.small, right: Space.small))
        for own in [search, note, nothing, scroll] as [NSView] { own.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        scroll.setContentHuggingPriority(.init(1), for: .vertical)
        let rows = lines.reduce(0) { $0 + Self.height($1) }
        NSLayoutConstraint.activate([widthAnchor.constraint(equalToConstant: width), heightAnchor.constraint(equalToConstant: min(tallest, max(240, rows + 60)))])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("지난 대화")
        show()
        select(0)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private var isSearching: Bool { search.text.contains { !$0.isWhitespace } }

    private static func lines(_ hits: [RecordHit], isSearching: Bool) -> [Line] {
        guard isSearching else { return hits.map(Line.hit) }
        let (here, there) = (hits.filter(\.isHere), hits.filter { !$0.isHere })
        return (here.isEmpty ? [] : [.head("이 문서")] + here.map(Line.hit)) + (there.isEmpty ? [] : [.head("다른 문서")] + there.map(Line.hit))
    }

    private static func height(_ line: Line) -> CGFloat { if case .head = line { 26 } else { 46 } }

    /// 보관한 것이 달라졌거나 찾는 말을 쳤다. 달라진 것이 없으면 그대로 둔다.
    ///
    /// `isReady`면 뒤에서 읽던 것을 다 읽어 결과가 정해졌다. 치는 동안 하지 못한 말을 한다.
    func renew(isNewQuery: Bool = false, isReady: Bool = false) {
        if isNewQuery { told = nil }
        let next = Self.lines(find(search.text), isSearching: isSearching)
        defer { if isNewQuery || isReady && isSearching { tellCount() } }
        guard next != lines else { return show(isSame: true) }
        let old = selected
        let row = table.selectedRow
        // 지운 줄에 초점이 있었으면 그 자리에 온 줄이 이어 받는다.
        let hadFocus = (table.window?.firstResponder as? NSView)?.isDescendant(of: table) == true
        lines = next
        show()
        let same = isNewQuery ? nil : lines.firstIndex { if case .hit(let own) = $0 { own.record.id == old?.record.id } else { false } }
        select(same ?? (isNewQuery ? 0 : row))
        // 줄의 지우기 단추에 있던 초점은 그 단추와 함께 사라진다. 이어 받은 줄로 돌린다.
        if hadFocus { window?.makeFirstResponder(selected == nil ? first : table) }
    }

    private func tellCount() { Announcer.say(lines.isEmpty ? (isPartial() ? nil : "검색 결과가 없습니다") : "\(lines.filter { if case .hit = $0 { true } else { false } }.count)개, \(spoken)", from: self) }

    private func show(isSame: Bool = false) {
        if !isSame { table.reloadData() }
        nothing.stringValue = isSearching ? (isPartial() ? "검색 중…" : "검색 결과가 없습니다") : "이 문서의 지난 대화가 없습니다.\n다른 문서의 대화는 찾아서 엽니다."
        nothing.isHidden = !lines.isEmpty
        let words = told ?? trouble()
        if note.stringValue != words ?? "" { note.stringValue = words ?? "" }
        note.isHidden = words == nil
    }

    /// 하지 못한 일을 목록 위에 적는다. 다른 말을 찾을 때까지 남는다.
    func tell(_ words: String) {
        told = words
        show(isSame: true)
        Announcer.say(words, from: self)
    }

    /// 하던 일이 되었다. 앞의 말은 더 맞지 않는다.
    func untell() {
        told = nil
        show(isSame: true)
    }

    // MARK: 고르기

    private var selected: RecordHit? { hit(table.selectedRow) }
    private func hit(_ row: Int) -> RecordHit? { if lines.indices.contains(row), case .hit(let own) = lines[row] { own } else { nil } }
    private var spoken: String { selected.map(RecordRow.spoken) ?? "" }

    /// 이 줄이나, 고를 수 없는 줄이면 가장 가까운 줄을 고른다. 아래쪽이 먼저다.
    private func select(_ row: Int) {
        let row = min(max(row, 0), lines.count - 1)
        guard let near = (max(row, 0)..<max(lines.count, 1)).first(where: { hit($0) != nil }) ?? lines.indices.last(where: { hit($0) != nil && $0 < row }) else { return table.deselectAll(nil) }
        table.selectRowIndexes([near], byExtendingSelection: false)
        table.scrollRowToVisible(near)
    }

    private func move(_ way: Int) {
        var row = table.selectedRow + way
        while lines.indices.contains(row), hit(row) == nil { row += way }
        guard lines.indices.contains(row) else { return }
        table.selectRowIndexes([row], byExtendingSelection: false)
        table.scrollRowToVisible(row)
        Announcer.say(spoken, from: self)
    }

    /// 찾는 칸에서 누른 글쇠. 칸에 있는 채로 줄을 고르고 연다.
    private func key(_ selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.moveDown(_:)): move(1)
        case #selector(NSResponder.moveUp(_:)): move(-1)
        case #selector(NSResponder.insertNewline(_:)): openSelected()
        case #selector(NSResponder.cancelOperation(_:)): onClose()
        default: return false
        }
        return true
    }

    /// 목록에서 누른 글쇠
    private func press(_ event: NSEvent) -> Bool {
        switch event.specialKey {
        case .carriageReturn, .enter: openSelected()
        case .delete, .deleteForward, .backspace: if let selected { onDelete(selected) }
        case _ where event.charactersIgnoringModifiers == " ": openSelected()
        case _ where event.charactersIgnoringModifiers == "\u{1b}": onClose()
        default: return false
        }
        return true
    }

    private func openSelected() { if let selected { onOpen(selected) } else { NSSound.beep() } }
    @objc private func clicked() { if let own = hit(table.clickedRow) { onOpen(own) } }

    // MARK: 표

    func numberOfRows(in tableView: NSTableView) -> Int { lines.count }
    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat { Self.height(lines[row]) }
    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool { hit(row) != nil }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow(inset: 0) }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        switch lines[index] {
        case .head(let name):
            let own = row([Label(name, Typeface.label, Palette.secondaryText)])
            own.edgeInsets = NSEdgeInsets(top: 6, left: 8, bottom: 0, right: 8)
            return own
        case .hit(let hit): return RecordRow(hit, onOpen: { [weak self] in self?.onOpen(hit) }, onDelete: { [weak self] in self?.onDelete(hit) })
        }
    }

    override func cancelOperation(_ sender: Any?) { onClose() }
}

extension RecordList {
    /// 시험이 읽는다. 머리는 이름만 있다.
    var shown: [(title: String, detail: String)] { lines.map { if case .hit(let own) = $0 { (own.record.title, RecordRow.detail(own)) } else if case .head(let name) = $0 { (name, "") } else { ("", "") } } }
}

/// 글쇠를 표보다 먼저 보는 표
@MainActor
private final class RecordTable: NSTableView {
    var onKey: (NSEvent) -> Bool = { _ in false }

    init() {
        super.init(frame: .zero)
        addTableColumn(NSTableColumn(identifier: .init("only")))
        (headerView, backgroundColor, style, intercellSpacing) = (nil, .clear, .plain, .zero)
        setAccessibilityLabel("지난 대화")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func keyDown(with event: NSEvent) { if !onKey(event) { super.keyDown(with: event) } }
}

/// 지난 대화 하나: 처음 한 부탁과 때, 지우기
@MainActor
final class RecordRow: NSView {
    private let onOpen: () -> Void
    private let onDelete: () -> Void

    init(_ hit: RecordHit, onOpen: @escaping () -> Void, onDelete: @escaping () -> Void) {
        (self.onOpen, self.onDelete) = (onOpen, onDelete)
        super.init(frame: .zero)
        let title = Label(hit.record.title, NSFont.systemFont(ofSize: 13, weight: .medium))
        // 문서 이름이 길어도 찾은 말은 보인다. 이름은 폭의 반까지만 쓰고 가운데를 줄인다.
        let document = Label(hit.isHere ? "" : hit.record.document + " ·", Typeface.label, Palette.secondaryText)
        document.lineBreakMode = .byTruncatingMiddle
        document.setContentCompressionResistancePriority(.init(260), for: .horizontal)
        document.isHidden = hit.isHere
        let words = Label(hit.words ?? Self.when(hit.record.changed), Typeface.label, Palette.secondaryText)
        let detail = row([document, words], spacing: 4)
        let close = CloseMark("지우기") { onDelete() }
        for own in [title, words] {
            own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            own.lineBreakMode = .byTruncatingTail
        }
        for view in [title, detail, close] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            title.topAnchor.constraint(equalTo: topAnchor, constant: 6), title.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8), title.trailingAnchor.constraint(lessThanOrEqualTo: close.leadingAnchor, constant: -6),
            detail.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 1), detail.leadingAnchor.constraint(equalTo: title.leadingAnchor), detail.trailingAnchor.constraint(lessThanOrEqualTo: close.leadingAnchor, constant: -6),
            document.widthAnchor.constraint(lessThanOrEqualTo: widthAnchor, multiplier: 0.5),
            close.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6), close.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        toolTip = [hit.record.title, hit.isHere ? nil : hit.record.document].compactMap { $0 }.joined(separator: "\n")
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        setAccessibilityLabel(Self.spoken(hit))
        setAccessibilityCustomActions([NSAccessibilityCustomAction(name: "지우기") { [weak self] in self?.onDelete(); return true }])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func accessibilityPerformPress() -> Bool { onOpen(); return true }

    /// 둘째 줄: 다른 문서면 그 이름, 그리고 찾은 말의 앞뒤나 때
    static func detail(_ hit: RecordHit) -> String { [hit.isHere ? nil : hit.record.document, hit.words ?? when(hit.record.changed)].compactMap { $0 }.joined(separator: " · ") }
    static func spoken(_ hit: RecordHit) -> String { "\(hit.record.title), \(detail(hit))" }

    static func when(_ date: Date, now: Date = .now, calendar: Calendar = .current) -> String {
        let style = Date.FormatStyle(locale: Locale(identifier: "ko_KR"), calendar: calendar, timeZone: calendar.timeZone)
        if calendar.isDate(date, inSameDayAs: now) { return "오늘 " + date.formatted(style.hour().minute()) }
        if let yesterday = calendar.date(byAdding: .day, value: -1, to: now), calendar.isDate(date, inSameDayAs: yesterday) { return "어제 " + date.formatted(style.hour().minute()) }
        return calendar.isDate(date, equalTo: now, toGranularity: .year) ? date.formatted(style.month().day()) : date.formatted(style.year().month().day())
    }
}
