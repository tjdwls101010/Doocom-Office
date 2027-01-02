import AppKit
import DesignSystem
import DoocomKit

/// 사이드바가 문서에게 묻고 시키는 것
@MainActor
protocol SidebarSource: AnyObject {
    var outline: [OutlineEntry] { get }
    var pageCount: Int { get }
    func pageSize(_ page: Int) -> CGSize
    func drawPage(_ page: Int, in context: CGContext)
    /// 쪽마다 실제로 찍히는 쪽 번호
    var printedNumbers: [String?] { get }
    /// 그 쪽에서 처음 읽을 글
    func firstLine(ofPage page: Int) -> String?
    /// 앞의 `limit`개만 자세히 받는다. 정규식이 틀렸으면 까닭을 던진다.
    func matches(_ query: FindQuery, limit: Int) throws -> Matches
    /// 커서 뒤(`backward`면 앞)의 첫 것을 고른다. 끝까지 없으면 처음부터다.
    func findNext(_ query: FindQuery, backward: Bool) throws -> Bool
    /// 지금 바꿀 수 있는 문서인가
    var canReplace: Bool { get }
    /// 바꾸고, 한 일을 말로 돌려준다.
    func replaceAll(_ replacement: Replacement) throws -> String?
    func replaceOne(_ replacement: Replacement) throws -> String?
    func openReplaceDialog()
    /// 문서를 고치거나 되돌리면 달라지는 수
    var version: String { get }
    /// 지금 고른 것의 두 끝
    var selected: (from: String, to: String)? { get }
    func go(toPage page: Int)
    func go(to address: String, _ end: String)
    /// 고를 것을 골랐다. 초점을 본문으로 돌린다.
    func returnToDocument()
    var isEditable: Bool { get }
    /// 작업 기록이 달라질 때마다 달라지는 수
    var historyVersion: UInt64 { get }
    var history: HistoryList { get }
    func historyDetail(_ id: UInt64) -> HistoryDetail?
    func travel(to id: UInt64)
    /// 이전 시점에서 마지막 작업으로. 치던 것은 버린다.
    func goToLatest()
    func restoreDropped(_ id: UInt64)
    /// 지금 문서를 지난 때와 견준다. `name`은 그 문서를 부르는 말이다("문서를 연 시점").
    func compare(with past: EngineSession.Past, named name: String)
    func endComparing()
    /// 조합 중인 글자와 숫자 칸에 치던 수를 넣지 않고 버린다.
    func dropTyping()
}

struct FindQuery: Equatable {
    var text = ""
    var matchesCase = false
    var wholeWord = false
    var usesPattern = false

    /// `text.replace`의 `find`와 같은 꼴
    var json: JSONValue { ["text": .string(text), "match_case": .bool(matchesCase), "whole_word": .bool(wholeWord), "regex": .bool(usesPattern)] }
}

/// 왼쪽의 열린 문서들과 개요·쪽·찾기·기록
@MainActor
final class SidebarView: Surface, TabLanding {
    static let width: CGFloat = 220
    enum Pane: Int, Sendable { case outline, pages, find, history }

    private lazy var strip = TabStrip(["개요", "쪽", "찾기", "기록"], name: "사이드바", fills: true) { [weak self] in self?.show(Pane(rawValue: $0) ?? .outline) }
    private let outline: OutlinePane
    private let pages: PagesPane
    private var state: DocumentState?
    private weak var source: SidebarSource?
    let open = OpenList()
    let find: FindPane
    let history: HistoryPane
    /// 비교하는 동안 기록의 자리에 있다.
    let compare = ComparePane()
    var isComparing = false { didSet { if isComparing != oldValue { show(pane) } } }
    var pane: Pane { Pane(rawValue: strip.selected) ?? .outline }
    private let host: CommandHost
    private let settings: ToolButton
    /// 목록이 아래로 더 있을 때만 보인다.
    private let line = Hairline()

    init(source: SidebarSource, pictures: PagePictures, host: CommandHost) {
        self.host = host
        let command = CommandTable["app.settings"]
        settings = ToolButton(command.name, icon: command.icon) { button in
            // 눌러 옮겨 온 초점이 단추에 남으면, 설정을 닫고 치는 글이 갈 데가 없다.
            if NSApplication.shared.currentEvent?.type == .leftMouseUp, button.window?.firstResponder === button { host.returnToDocument() }
            host.perform(command.id)
        }
        settings.takesFocus = true
        outline = OutlinePane(source: source)
        pages = PagesPane(source: source, pictures: pictures)
        find = FindPane(source: source)
        history = HistoryPane(source: source)
        self.source = source
        super.init(Palette.frame)
        fixed(width: Self.width)
        strip.translatesAutoresizingMaskIntoConstraints = false
        open.translatesAutoresizingMaskIntoConstraints = false
        addSubview(open)
        addSubview(strip)
        NSLayoutConstraint.activate([
            open.topAnchor.constraint(equalTo: topAnchor), open.leadingAnchor.constraint(equalTo: leadingAnchor), open.trailingAnchor.constraint(equalTo: trailingAnchor),
            strip.topAnchor.constraint(equalTo: open.bottomAnchor, constant: Space.medium), strip.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.medium),
            strip.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.medium), strip.heightAnchor.constraint(equalToConstant: Height.control),
        ])
        // Tab의 차례는 놓인 차례다. 단추가 마지막이다.
        for view in [line, outline, pages, find, history, compare, settings] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        for view in [outline, pages, find, history, compare] as [NSView] {
            // 숨은 장의 제약도 살아 있다. 윈도우가 낮아 찾기의 칸들이 다 들어가지 않으면, 줄어드는 것은 장이지 단추가 아니다.
            let bottom = view.bottomAnchor.constraint(equalTo: line.topAnchor)
            bottom.priority = .defaultHigh
            NSLayoutConstraint.activate([
                view.topAnchor.constraint(equalTo: strip.bottomAnchor, constant: Space.small), view.leadingAnchor.constraint(equalTo: leadingAnchor),
                view.trailingAnchor.constraint(equalTo: trailingAnchor), bottom,
            ])
            view.clipsToBounds = true
            for scroll in Self.scrolls(in: view) {
                scroll.contentView.postsBoundsChangedNotifications = true
                scroll.documentView?.postsFrameChangedNotifications = true
                NotificationCenter.default.addObserver(self, selector: #selector(markMore), name: NSView.boundsDidChangeNotification, object: scroll.contentView)
                NotificationCenter.default.addObserver(self, selector: #selector(markMore), name: NSView.frameDidChangeNotification, object: scroll.documentView)
            }
        }
        NSLayoutConstraint.activate([
            settings.heightAnchor.constraint(equalToConstant: Height.control), line.heightAnchor.constraint(equalToConstant: 1),
            line.leadingAnchor.constraint(equalTo: leadingAnchor), line.trailingAnchor.constraint(equalTo: trailingAnchor), line.bottomAnchor.constraint(equalTo: settings.topAnchor, constant: -Space.tiny),
            // 고른 줄의 둥근 바탕과 왼쪽 끝이 맞는다.
            settings.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.small), settings.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Space.tiny),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("사이드바")
        registerForDraggedTypes([TabDrag.type])
        tellKeys()
        show(.outline)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func select(_ pane: Pane) { strip.select(pane.rawValue) }

    override func layout() {
        open.fit()
        super.layout()
        FocusOrder.link(self)
        markMore()
    }

    private static func scrolls(in view: NSView) -> [NSScrollView] { (view as? NSScrollView).map { [$0] } ?? view.subviews.flatMap(scrolls) }

    override func viewDidUnhide() {
        super.viewDidUnhide()
        markMore()
    }

    /// 보이는 목록이 아래로 더 있는가. 굴릴 때마다 불리므로 보이는 장의 것만 본다.
    @objc private func markMore() {
        let shown: SidebarList = switch pane { case .outline: outline; case .pages: pages; case .find: find.list; case .history: isComparing ? compare : history }
        let scroll = shown.table.enclosingScrollView
        let hasMore = scroll.map { !$0.isHidden && $0.documentVisibleRect.maxY < ($0.documentView?.frame.maxY ?? 0) - 0.5 } ?? false
        if (line.alphaValue == 1) != hasMore { line.alphaValue = hasMore ? 1 : 0 }
    }

    /// 단추의 이름과 단축키를 말한다. 설정에서 단축키를 바꾸면 다시 부른다.
    func tellKeys() { settings.toolTip = ControlSet.tip(CommandTable["app.settings"], state ?? host.state, host.keymap) }

    // MARK: 끌어 온 문서

    /// 화면의 이 자리에 놓으면 들어갈 줄. 사이드바의 밖이거나 사이드바가 숨어 있으면 없다.
    func place(atScreen point: NSPoint) -> Int? {
        guard let window, !isHiddenOrHasHiddenAncestor else { return nil }
        let own = window.convertPoint(fromScreen: point)
        return bounds.contains(convert(own, from: nil)) ? open.place(at: own) : nil
    }

    var isReceiving: Bool { open.isReceiving }

    /// 끌어 온 것이 이 자리에 있다. 없으면 떠났다.
    func receive(_ point: NSPoint?) {
        // 목록이 나타나면 같은 자리가 다른 줄이 된다. 나타난 뒤에 다시 본다.
        guard let point, let index = place(atScreen: point) else { return open.receive(at: nil) }
        open.receive(at: index)
        place(atScreen: point).map(open.receive)
    }

    private func place(of sender: any NSDraggingInfo) -> NSPoint? {
        guard TabDrag.dragged != nil, let window else { return nil }
        return window.convertPoint(toScreen: sender.draggingLocation)
    }
    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { draggingUpdated(sender) }
    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation {
        guard let point = place(of: sender) else { return [] }
        receive(point)
        return .move
    }
    override func draggingExited(_ sender: (any NSDraggingInfo)?) { receive(nil) }
    override func draggingEnded(_ sender: any NSDraggingInfo) { receive(nil) }
    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        guard let index = place(of: sender).flatMap(place(atScreen:)), let window else { return false }
        receive(nil)
        return TabDrag.drop(into: window, at: index)
    }

    /// 초점이 다닐 곳이 달라졌다.
    func relink() { FocusOrder.link(self) }

    /// 보이는 장에서 바로 쓸 것에 초점을 둔다.
    func takeFocus() {
        FocusOrder.link(self)
        let own: NSView = switch pane {
        case .find: find.box.input
        case .pages: pages.table
        case .outline: outline.table
        case .history: isComparing ? compare.table : history.table
        }
        // 개요가 없는 문서에서는 목록 대신 안내하는 글이 보인다.
        window?.makeFirstResponder(own.isHiddenOrHasHiddenAncestor ? strip : own)
    }

    override func cancelOperation(_ sender: Any?) {
        if isComparing, pane == .history { source?.endComparing() }
        source?.returnToDocument()
    }

    /// 그 장을 열고 목록에 초점을 둔다. 개요가 없는 문서에서 빈 개요를 보이지 않고 쪽을 보인다.
    func open(_ pane: Pane) {
        let own = pane == .outline && !outline.hasEntries ? .pages : pane
        select(own)
        takeFocus()
    }

    private func show(_ pane: Pane) {
        (outline.isHidden, pages.isHidden, find.isHidden, history.isHidden) = (pane != .outline, pane != .pages, pane != .find, pane != .history || isComparing)
        compare.isHidden = pane != .history || !isComparing
        FocusOrder.link(self)
        reload()
        markMore()
    }

    /// 문서의 내용이 바뀐 뒤에 부른다. 보이는 장만 다시 읽는다.
    func reload() {
        switch pane {
        case .outline: outline.reload()
        case .pages: pages.reload()
        case .find: find.search()
        case .history: if !isComparing { history.reload() }
        }
        state.map(update)
    }

    /// 기록 목록에 초점이 있는가
    var isInHistory: Bool { pane == .history && !isComparing && FocusOrder.holds(history, in: window) }

    /// 되돌리거나 기록을 따라 옮겨 갔다. 치는 동안과 달리 목록이 바로 따라온다.
    func followHistory() { if pane == .history, !isComparing, !isHiddenOrHasHiddenAncestor { history.reload() } }

    func update(_ state: DocumentState) {
        self.state = state
        if pane == .pages { pages.show(current: state.page - 1) }
        if pane == .outline { outline.show(at: state.place.from) }
        if pane == .find {
            find.mark()
            find.update()
        }
    }
}

/// 사이드바의 목록 하나. 줄마다의 모습만 다르다.
@MainActor
class SidebarList: NSView, NSTableViewDataSource, NSTableViewDelegate {
    let table: NSTableView
    /// 목록의 위에 다른 것을 둘 때 그만큼 내린다.
    private(set) var top = NSLayoutConstraint()
    private let note = Label("", Typeface.body, Palette.secondaryText, wraps: true)

    init(_ name: String, table: NSTableView = NSTableView()) {
        self.table = table
        super.init(frame: .zero)
        let first = NSTableColumn(identifier: .init("only"))
        table.addTableColumn(first)
        (table.headerView, table.backgroundColor, table.style, table.intercellSpacing) = (nil, .clear, .plain, .zero)
        (table.dataSource, table.delegate, table.target) = (self, self, self)
        table.action = #selector(picked)
        table.columnAutoresizingStyle = .firstColumnOnlyAutoresizingStyle
        table.setAccessibilityLabel(name)
        let scroll = NSScrollView()
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (table, true, false, true)
        scroll.translatesAutoresizingMaskIntoConstraints = false
        addSubview(scroll)
        top = scroll.topAnchor.constraint(equalTo: topAnchor)
        NSLayoutConstraint.activate([top, scroll.leadingAnchor.constraint(equalTo: leadingAnchor), scroll.trailingAnchor.constraint(equalTo: trailingAnchor), scroll.bottomAnchor.constraint(equalTo: bottomAnchor)])
        note.isHidden = true
        note.translatesAutoresizingMaskIntoConstraints = false
        addSubview(note)
        NSLayoutConstraint.activate([
            note.topAnchor.constraint(equalTo: topAnchor, constant: Space.medium), note.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.large),
            note.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.large),
        ])
        note.preferredMaxLayoutWidth = SidebarView.width - Space.large * 2
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 보여 줄 것이 없는 까닭
    func explain(_ text: String?) {
        note.stringValue = text ?? ""
        note.isHidden = text == nil
        table.enclosingScrollView?.isHidden = text != nil
    }

    /// 화면이 스스로 고르는 중이다. 사람이 고른 것이 아니므로 본문을 옮기지 않는다.
    private var isShowing = false

    func show(row: Int?) {
        isShowing = true
        defer { isShowing = false }
        guard let row else { return table.deselectAll(nil) }
        guard table.selectedRow != row else { return }
        table.selectRowIndexes([row], byExtendingSelection: false)
        table.scrollRowToVisible(row)
    }

    /// 화살표로 옮긴 줄. 초점은 목록에 둔 채 본문이 따라온다.
    func follow(_ index: Int) {}

    func tableViewSelectionDidChange(_ notification: Notification) {
        guard !isShowing, table.window?.firstResponder === table, NSApplication.shared.currentEvent?.type != .leftMouseDown, table.selectedRow >= 0 else { return }
        follow(table.selectedRow)
    }

    var count: Int { 0 }
    func cell(_ index: Int) -> NSView { NSView() }
    func pick(_ index: Int) {}
    /// 화살표로 고른 줄에서 Return을 눌렀다.
    func enter(_ index: Int) { pick(index) }
    func rowHeight(_ index: Int) -> CGFloat { Height.control }

    @objc private func picked() { if table.clickedRow >= 0 { pick(table.clickedRow) } }
    /// 화살표로 고른 줄로 Return을 눌러 간다.
    override func keyDown(with event: NSEvent) {
        switch event.keyCode {
        case 0x24 where table.selectedRow >= 0: enter(table.selectedRow)
        // 표는 Tab과 ⎋를 쓰지 않고 넘긴다.
        case 0x30: event.modifierFlags.contains(.shift) ? window?.selectKeyView(preceding: table) : window?.selectKeyView(following: table)
        case 0x35: cancelOperation(nil)
        default: super.keyDown(with: event)
        }
    }
    override func cancelOperation(_ sender: Any?) { superview?.cancelOperation(sender) }
    func numberOfRows(in tableView: NSTableView) -> Int { count }
    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? { cell(row) }
    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat { rowHeight(row) }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow() }
}

/// 고른 줄을 옅은 강조색으로 둥글게 칠한다.
final class SoftRow: NSTableRowView, ShowsAccent {
    private let inset: CGFloat

    /// `inset`은 줄의 양옆에서 들어갈 만큼이다. 목록이 창을 꽉 채우지 않고 다른 것과 옆 줄이 맞아야 하면 0이다.
    init(inset: CGFloat = 8) {
        self.inset = inset
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func drawSelection(in dirtyRect: NSRect) {
        accents.soft.setFill()
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: inset, dy: 1), xRadius: Radius.control, yRadius: Radius.control)
        shape.fill()
        markEdge(shape)
    }
    /// 고른 줄의 글이 흰색으로 바뀌지 않게 한다.
    override var interiorBackgroundStyle: NSView.BackgroundStyle { .normal }
}

@MainActor
final class OutlinePane: SidebarList {
    private weak var source: SidebarSource?
    private var entries: [OutlineEntry] = []

    init(source: SidebarSource) {
        self.source = source
        super.init("개요")
    }

    var hasEntries: Bool { !(source?.outline ?? []).isEmpty }

    func reload() {
        let known = source?.outline ?? []
        guard known != entries || entries.isEmpty else { return }
        entries = known
        table.reloadData()
        explain(entries.isEmpty ? "개요가 없습니다. 제목에 “개요 1” 같은 스타일을 주면 여기에 모입니다." : nil)
    }

    /// 커서가 든 제목을 고른 것으로 보인다.
    func show(at address: String) {
        // 주소의 수들을 앞에서부터 견주면 문서에 나오는 차례다.
        func place(_ address: String) -> [Int] { address.split { !$0.isNumber }.compactMap { Int($0) } }
        let here = place(address)
        guard let index = entries.lastIndex(where: { !here.lexicographicallyPrecedes(place($0.at)) }) else { return show(row: nil) }
        show(row: index)
    }

    override var count: Int { entries.count }

    override func cell(_ index: Int) -> NSView {
        let entry = entries[index]
        // 가장 높은 단계가 2인 문서도 있다. 거기서부터 들여 쓴다.
        let level = entry.level - (entries.map(\.level).min() ?? 1) + 1
        let title = [entry.label, entry.text].compactMap { $0 }.joined(separator: " ")
        let text = Label(title, level == 1 ? Typeface.strong : Typeface.body, level == 1 ? Palette.text : Palette.secondaryText)
        text.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        text.toolTip = title
        let line = row([text, spacer(), Label(entry.page.map { "\($0)" } ?? "", Typeface.digits, Palette.secondaryText)])
        line.edgeInsets = NSEdgeInsets(top: 0, left: Space.large + CGFloat(min(level, 6) - 1) * Space.medium, bottom: 0, right: Space.large)
        return line
    }

    override func pick(_ index: Int) {
        follow(index)
        source?.returnToDocument()
    }

    override func follow(_ index: Int) { source?.go(to: entries[index].at, entries[index].at) }
}

@MainActor
final class PagesPane: SidebarList {
    private weak var source: SidebarSource?
    private let pictures: PagePictures
    private static let picture: CGFloat = 116

    init(source: SidebarSource, pictures: PagePictures) {
        (self.source, self.pictures) = (source, pictures)
        super.init("쪽")
    }

    /// 다시 읽어도 고른 쪽과 굴려 둔 자리는 그대로다.
    func reload() {
        let row = table.selectedRow
        table.reloadData()
        if (0..<count).contains(row) { show(row: row) }
    }

    func show(current: Int) {
        if current < count { show(row: current) }
    }

    override var count: Int { source?.pageCount ?? 0 }

    private func size(_ index: Int) -> CGSize {
        let own = source?.pageSize(index) ?? .zero
        let scale = own.width > 0 ? min(Self.picture / own.width, 170 / own.height) : 0
        return CGSize(width: (own.width * scale).rounded(), height: (own.height * scale).rounded())
    }

    override func rowHeight(_ index: Int) -> CGFloat { max(size(index).height, 20) + 36 }

    override func cell(_ index: Int) -> NSView {
        let picture = PageThumbnail(page: index, pictures: pictures).fixed(width: size(index).width, height: size(index).height)
        let stack = column([picture, Label("\(index + 1)", Typeface.digits, Palette.secondaryText)], spacing: Space.tiny, align: .centerX)
        stack.edgeInsets = NSEdgeInsets(top: Space.small, left: 0, bottom: Space.small, right: 0)
        let holder = NSView()
        stack.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(stack)
        NSLayoutConstraint.activate([stack.centerXAnchor.constraint(equalTo: holder.centerXAnchor), stack.topAnchor.constraint(equalTo: holder.topAnchor)])
        return holder
    }

    override func pick(_ index: Int) {
        follow(index)
        source?.returnToDocument()
    }

    override func follow(_ index: Int) { source?.go(toPage: index) }
}

/// 쪽 하나를 작게 그린 것
@MainActor
final class PageThumbnail: NSView {
    private let page: Int
    private let pictures: PagePictures

    init(page: Int, pictures: PagePictures) {
        (self.page, self.pictures) = (page, pictures)
        super.init(frame: .zero)
        setAccessibilityElement(true)
        setAccessibilityRole(.image)
        setAccessibilityLabel("\(page + 1)쪽")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        context.setFillColor(.white)
        context.fill(bounds)
        let width = Int((bounds.width * (window?.backingScaleFactor ?? 2)).rounded(.up))
        if let own = pictures.isSharp(page, width: width) ? pictures.drawn(page) : pictures.make(page, width: width) { PagePictures.put(own, in: bounds, context) }
        Palette.fieldBorder.setStroke()
        NSBezierPath(rect: bounds.insetBy(dx: 0.5, dy: 0.5)).stroke()
    }
}
