import AppKit
import DesignSystem

/// 한 윈도우에 탭으로 묶인 문서 하나
struct OpenDocument: Equatable {
    /// 줄에 하나만 보인다. 앞의 것이 먼저다.
    enum Mark: Equatable {
        case working
        /// 두컴 AI가 고치고 아직 확인하지 않은 곳의 수
        case toCheck(Int)
        /// 다른 탭을 보는 동안 두컴 AI의 답이 끝났다.
        case news
        case unsaved

        var told: String {
            switch self {
            case .working: "두컴 AI가 일하는 중"
            case .toCheck(let count): "확인할 곳 \(count)개"
            case .news: "두컴 AI의 새 답"
            case .unsaved: "저장하지 않음"
            }
        }
    }

    let id: ObjectIdentifier
    /// 확장자를 뺀 이름
    var name: String
    var file: URL?
    var mark: Mark?
    /// 마지막으로 저장한 때와, 그 뒤로 고쳤는가
    var saved: Date?
    var isEdited = false
    /// 이름이 같은 다른 문서와 가릴 말
    var hint: String?

    /// 마우스를 올리면 나오는 말. 다른 탭의 저장한 때는 여기 말고 볼 곳이 없다.
    var detail: String {
        let when = SavedWords.exact(saved).map { $0 + (isEdited ? " · 고친 내용 있음" : "") }
        return [file.map { ($0.path as NSString).abbreviatingWithTildeInPath } ?? "아직 저장한 적이 없는 문서", when, mark == .unsaved ? nil : mark?.told].compactMap { $0 }.joined(separator: "\n")
    }

    /// 이름이 같은 것끼리는 확장자를, 그것도 같으면 폴더의 이름을 붙인다.
    static func told(apart all: [OpenDocument]) -> [OpenDocument] {
        all.map { own in
            var own = own
            let twins = all.filter { $0.name == own.name && $0.id != own.id }
            guard !twins.isEmpty, let file = own.file else { return own }
            own.hint = twins.contains { $0.file?.pathExtension == file.pathExtension } ? file.deletingLastPathComponent().lastPathComponent : file.pathExtension
            return own
        }
    }
}

/// 사이드바의 맨 위, 열린 문서들. 문서가 하나면 통째로 없다.
@MainActor
final class OpenList: NSView {
    static let header: CGFloat = 28
    private let list = OpenTable()
    private lazy var height = heightAnchor.constraint(equalToConstant: 0)
    private lazy var add = ToolButton("문서 열기", icon: .symbol("plus")) { [weak self] in self?.onAdd($0) }
    var table: NSTableView { list.table }

    var onPick: (ObjectIdentifier) -> Void { get { list.onPick } set { list.onPick = newValue } }
    /// 줄을 끌어 옮길 수 있는 문서의 윈도우
    var windowOf: (ObjectIdentifier) -> NSWindow? { get { list.windowOf } set { list.windowOf = newValue } }
    var onClose: (ObjectIdentifier) -> Void { get { list.onClose } set { list.onClose = newValue } }
    var menuOf: (ObjectIdentifier) -> NSMenu? { get { list.menuOf } set { list.menuOf = newValue } }
    var onAdd: (NSView) -> Void = { _ in }

    init() {
        super.init(frame: .zero)
        let title = Label("열린 문서", Typeface.label, Palette.secondaryText)
        add.toolTip = "새 문서나 열 문서 고르기"
        add.opensOnPress = true
        let line = Hairline()
        for view in [title, add, list, line] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            height,
            title.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.large), title.centerYAnchor.constraint(equalTo: topAnchor, constant: Space.tiny + Self.header / 2),
            add.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.small), add.centerYAnchor.constraint(equalTo: title.centerYAnchor),
            list.topAnchor.constraint(equalTo: topAnchor, constant: Space.tiny + Self.header), list.leadingAnchor.constraint(equalTo: leadingAnchor), list.trailingAnchor.constraint(equalTo: trailingAnchor),
            line.topAnchor.constraint(equalTo: list.bottomAnchor, constant: Space.small), line.leadingAnchor.constraint(equalTo: leadingAnchor), line.trailingAnchor.constraint(equalTo: trailingAnchor), line.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        isHidden = true
        clipsToBounds = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func cancelOperation(_ sender: Any?) { superview?.cancelOperation(sender) }

    private var known: (all: [OpenDocument], current: ObjectIdentifier)?
    /// 끌어 온 문서를 받는 중인가. 문서가 하나라 숨은 목록도 그동안은 보인다.
    private(set) var isReceiving = false
    /// 끌어 온 것이 들어갈 자리의 선
    private let mark = PlaceLine()

    /// 끌어 온 것이 `index`번째 줄 앞에 들어간다고 보인다. 없으면 끌기가 떠났다.
    func receive(at index: Int?) {
        if isReceiving != (index != nil) {
            isReceiving = index != nil
            known.map { show($0.all, current: $0.current) }
            superview?.layoutSubtreeIfNeeded()
        }
        mark.isHidden = index == nil
        guard let index else { return }
        if mark.superview == nil { list.table.addSubview(mark) }
        let y = min(CGFloat(index) * OpenTable.rowHeight, max(0, list.table.bounds.height - 2))
        mark.frame = CGRect(x: 10, y: max(0, y - 1), width: list.table.bounds.width - 20, height: 2)
        list.table.scrollToVisible(mark.frame.insetBy(dx: 0, dy: -OpenTable.rowHeight / 2))
    }

    /// 이 자리(창의 좌표)에 놓으면 몇째 줄 앞에 들어가는가. 줄의 아래 절반이면 그 뒤다. 목록의 위(제목)면 맨 앞이고, 아래면 맨 뒤다.
    func place(at point: NSPoint) -> Int {
        let (own, here) = (list.table.convert(point, from: nil), convert(point, from: nil))
        guard !isHidden, here.y > list.frame.minY else { return max(list.count, known?.all.count ?? 0) }
        if here.y > list.frame.maxY { return 0 }
        return min(list.count, max(0, Int((own.y / OpenTable.rowHeight).rounded())))
    }

    /// 문서들과, 이 윈도우의 문서. 하나면 숨는다.
    func show(_ all: [OpenDocument], current: ObjectIdentifier) {
        // 넘치는 목록에서 지금 문서의 줄이 밖에 있으면 어디에 있는지 모른다. 목록이 자리를 잡은 뒤에 보이게 한다. 사람이 굴려 다른 줄을 보고 있었으면 그 자리에 둔다.
        let at = list.table.enclosingScrollView?.contentView.bounds.minY ?? 0
        if known?.current != current || known?.all.map(\.id) != all.map(\.id) && showsCurrent { (hidesCurrent, needsLayout) = (true, true) }
        defer { if !hidesCurrent { stay(at) } }
        known = (all, current)
        let known = all.count > 1 || isReceiving ? all : []
        list.show(known, current: current)
        if isHidden == known.isEmpty { return fit() }
        isHidden = known.isEmpty
        fit()
        (superview as? SidebarView)?.relink()
    }

    private var hidesCurrent = false
    override func layout() {
        super.layout()
        guard hidesCurrent, !isHidden, list.bounds.height > 0 else { return }
        hidesCurrent = false
        reveal()
    }

    /// 지금 문서의 줄이 보이는가. 아직 자리를 잡지 않은 목록은 사람이 굴린 것이 아니다.
    private var showsCurrent: Bool { isHidden || hidesCurrent || table.selectedRow < 0 || list.bounds.height == 0 || table.visibleRect.insetBy(dx: 0, dy: -1).contains(table.rect(ofRow: table.selectedRow)) }

    private func stay(_ y: CGFloat) {
        guard let scroll = table.enclosingScrollView else { return }
        scroll.contentView.scroll(to: NSPoint(x: 0, y: max(0, min(y, CGFloat(list.count) * OpenTable.rowHeight - scroll.contentView.bounds.height))))
        scroll.reflectScrolledClipView(scroll.contentView)
    }

    private func reveal() { if table.selectedRow >= 0 { table.scrollRowToVisible(table.selectedRow) } }

    /// 사이드바 높이의 40%까지 자라고, 넘치면 안에서 굴린다.
    func fit() {
        let most = ((superview?.bounds.height ?? 0) * 0.4).rounded(.down)
        // 위의 줄과 목록 아래의 틈과 선
        let rest = Space.tiny + Self.header + Space.small + 1
        let wanted = isHidden ? 0 : rest + min(CGFloat(list.count) * OpenTable.rowHeight, max(most - rest, OpenTable.rowHeight * 2))
        if height.constant != wanted { height.constant = wanted }
    }

    /// 다른 탭의 목록과 굴려 둔 자리를 맞추고, 이 문서의 줄을 고른 것으로 보인다. 탭을 바꿀 때 목록이 움직이지 않는다.
    func follow(_ other: OpenList) {
        list.current.map(list.mark)
        guard let (from, to) = other.table.enclosingScrollView.flatMap({ from in table.enclosingScrollView.map { (from, $0) } }) else { return }
        layoutSubtreeIfNeeded()
        to.contentView.scroll(to: from.contentView.bounds.origin)
        to.reflectScrolledClipView(to.contentView)
        reveal()
    }
}

/// 열린 문서의 줄들
@MainActor
final class OpenTable: SidebarList {
    static let rowHeight: CGFloat = 28
    private(set) var all: [OpenDocument] = []
    private(set) var current: ObjectIdentifier?
    var onPick: (ObjectIdentifier) -> Void = { _ in }
    var onClose: (ObjectIdentifier) -> Void = { _ in }
    var menuOf: (ObjectIdentifier) -> NSMenu? = { _ in nil }
    var windowOf: (ObjectIdentifier) -> NSWindow? = { _ in nil }

    init() {
        let table = HistoryTable()
        super.init("열린 문서", table: table)
        table.menuOf = { [weak self] row in self.flatMap { own in own.all.indices.contains(row) ? own.menuOf(own.all[row].id) : nil } }
        // 문서가 하나 늘어도 옆으로 넘치지 않는다.
        table.enclosingScrollView?.hasHorizontalScroller = false
        table.setDraggingSourceOperationMask(.move, forLocal: true)
        table.setDraggingSourceOperationMask([], forLocal: false)
    }

    func show(_ now: [OpenDocument], current: ObjectIdentifier) {
        let old = all
        all = now
        if old.map(\.id) != now.map(\.id) { table.reloadData() } else {
            // 줄을 새로 만들면 마우스를 올려 둔 줄의 단추가 사라진다. 있는 줄만 고친다.
            for (index, own) in now.enumerated() where own != old[index] { (table.view(atColumn: 0, row: index, makeIfNecessary: false) as? OpenRow)?.show(own, at: index, of: now.count, isCurrent: own.id == current) }
        }
        if self.current != current || old.map(\.id) != now.map(\.id) || table.window?.firstResponder !== table { mark(current) }
        self.current = current
    }

    /// 이 윈도우의 문서를 고른 것으로 보인다. 화살표로 다른 줄에 가 있었어도 돌아온다.
    func mark(_ id: ObjectIdentifier) { show(row: all.firstIndex { $0.id == id }) }

    override var count: Int { all.count }
    override func rowHeight(_ index: Int) -> CGFloat { Self.rowHeight }

    override func cell(_ index: Int) -> NSView {
        let own = all[index]
        let row = OpenRow { [weak self] in self?.onClose(own.id) }
        row.show(own, at: index, of: all.count, isCurrent: own.id == current)
        row.setAccessibilityCustomActions([NSAccessibilityCustomAction(name: "닫기") { [weak self] in self?.onClose(own.id); return true }])
        return row
    }

    override func pick(_ index: Int) { onPick(all[index].id) }

    // MARK: 끌기

    /// 시트가 떠 있는 문서는 끌지 않는다.
    func tableView(_ tableView: NSTableView, pasteboardWriterForRow row: Int) -> (any NSPasteboardWriting)? {
        guard all.indices.contains(row), let window = windowOf(all[row].id), window.attachedSheet == nil else { return nil }
        let own = NSPasteboardItem()
        own.setString("\(window.windowNumber)", forType: TabDrag.type)
        return own
    }

    func tableView(_ tableView: NSTableView, draggingSession session: NSDraggingSession, willBeginAt screenPoint: NSPoint, forRowIndexes rowIndexes: IndexSet) {
        guard let row = rowIndexes.first, all.indices.contains(row), let window = windowOf(all[row].id) else { return }
        TabDrag.begin(window, at: screenPoint)
        // 떼면 그 자리에 윈도우가 생긴다. 돌아가는 그림이 있으면 되돌아온 것처럼 보인다.
        session.animatesToStartingPositionsOnCancelOrFail = false
        table.view(atColumn: 0, row: row, makeIfNecessary: false)?.alphaValue = 0.4
    }

    func tableView(_ tableView: NSTableView, draggingSession session: NSDraggingSession, endedAt screenPoint: NSPoint, operation: NSDragOperation) {
        for index in all.indices { table.view(atColumn: 0, row: index, makeIfNecessary: false)?.alphaValue = 1 }
        TabDrag.end(at: screenPoint, wasTaken: operation != [])
    }
    override func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { PlateRow() }

    override func tableViewSelectionDidChange(_ notification: Notification) {
        super.tableViewSelectionDidChange(notification)
        for index in all.indices { (table.view(atColumn: 0, row: index, makeIfNecessary: false) as? OpenRow)?.isPointed = index == table.selectedRow && table.window?.firstResponder === table && all[index].id != current }
    }
}

/// 끌어 온 줄이 들어갈 자리
private final class PlaceLine: NSView {
    override func draw(_ dirtyRect: NSRect) {
        Palette.accent.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: 1, yRadius: 1).fill()
    }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

/// 고른 문서의 줄은 밝은 판이 떠 있는 모습이다. 강조색은 그 아래 목록에서 고른 것에 쓴다.
final class PlateRow: NSTableRowView {
    override func drawSelection(in dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 8, dy: 1), xRadius: Radius.control, yRadius: Radius.control)
        NSGraphicsContext.saveGraphicsState()
        let shadow = NSShadow()
        (shadow.shadowColor, shadow.shadowOffset, shadow.shadowBlurRadius) = (NSColor.black.withAlphaComponent(0.12), NSSize(width: 0, height: -0.5), 1.5)
        shadow.set()
        Palette.plate.setFill()
        shape.fill()
        NSGraphicsContext.restoreGraphicsState()
        Palette.hairline.setStroke()
        shape.lineWidth = 0.5
        shape.stroke()
    }
    override var interiorBackgroundStyle: NSView.BackgroundStyle { .normal }
}

/// 문서 하나: 종이 그림, 이름, 상태. 마우스를 올리거나 화살표로 온 줄에는 상태의 자리에 닫기가 보인다.
@MainActor
final class OpenRow: NSView {
    private let name = FadingName()
    private let mark = NSStackView()
    private let close: ToolButton
    private var isOver = false { didSet { fit() } }
    /// 화살표로 와 있는 줄인가
    var isPointed = false { didSet { if isPointed != oldValue { fit() } } }

    init(onClose: @escaping () -> Void) {
        close = ToolButton("닫기", icon: .symbol("xmark")) { _ in onClose() }
        super.init(frame: .zero)
        close.isSlim = true
        close.toolTip = "이 문서 닫기"
        let paper = NSImageView()
        paper.image = Icon.symbol("doc").image(points: 11.5)
        paper.contentTintColor = Palette.secondaryText
        for view in [paper, name, mark, close] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
            view.centerYAnchor.constraint(equalTo: centerYAnchor).isActive = true
        }
        NSLayoutConstraint.activate([
            paper.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.large), paper.widthAnchor.constraint(equalToConstant: 14),
            name.leadingAnchor.constraint(equalTo: paper.trailingAnchor, constant: 6), name.heightAnchor.constraint(equalToConstant: 18),
            name.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -40),
            mark.centerXAnchor.constraint(equalTo: trailingAnchor, constant: -24), close.centerXAnchor.constraint(equalTo: mark.centerXAnchor),
        ])
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
        setAccessibilityElement(true)
        setAccessibilityRole(.staticText)
        fit()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func show(_ own: OpenDocument, at index: Int, of count: Int, isCurrent: Bool) {
        name.show(own.name, own.hint, isStrong: isCurrent)
        mark.arrangedSubviews.forEach { $0.removeFromSuperview() }
        own.mark.map { mark.addArrangedSubview(Self.view($0)) }
        toolTip = own.detail
        setAccessibilityLabel([own.name + (own.hint.map { " (\($0))" } ?? ""), own.mark?.told, isCurrent ? "지금 문서" : nil, "\(count)개 가운데 \(index + 1)번째"].compactMap { $0 }.joined(separator: ", "))
    }

    private static func view(_ own: OpenDocument.Mark) -> NSView {
        switch own {
        case .working:
            let own = NSProgressIndicator()
            (own.style, own.controlSize) = (.spinning, .small)
            own.startAnimation(nil)
            return own
        case .toCheck(let count): return Label(count > 99 ? "99+" : "\(count)", Typeface.digits, Palette.accent)
        case .news, .unsaved:
            let picture = NSImageView()
            picture.image = Icon.symbol(own == .news ? "text.bubble" : "circle.fill").image(points: own == .news ? 11 : 6)
            picture.contentTintColor = own == .news ? Palette.accent : Palette.secondaryText
            return picture
        }
    }

    private func fit() { (close.isHidden, mark.isHidden) = (!isOver && !isPointed, isOver || isPointed) }
    override func mouseEntered(with event: NSEvent) { isOver = true }
    override func mouseExited(with event: NSEvent) { isOver = false }
}

/// 넘치면 끝이 흐려지는 이름. 말줄임표보다 글자가 몇 개 더 보인다. 가릴 말(`hint`)은 이름이 길어도 남는다.
@MainActor
final class FadingName: NSView {
    private var (name, hint) = (NSAttributedString(), NSAttributedString())
    private static let fade: CGFloat = 20

    func show(_ text: String, _ side: String?, isStrong: Bool) {
        name = NSAttributedString(string: text, attributes: [.font: isStrong ? Typeface.strong : Typeface.body, .foregroundColor: Palette.text])
        hint = NSAttributedString(string: side ?? "", attributes: [.font: Typeface.label, .foregroundColor: Palette.secondaryText])
        needsDisplay = true
    }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        let (size, side) = (name.size(), hint.size())
        // 가릴 말도 이름보다 길 수 있다. 절반까지만 준다.
        let kept = hint.length > 0 ? min(side.width, bounds.width / 2) + 6 : 0
        let room = min(size.width, bounds.width - kept)
        draw(name, size, CGRect(x: 0, y: 0, width: room, height: bounds.height), context)
        if kept > 0 { draw(hint, side, CGRect(x: room + 6, y: 0, width: kept - 6, height: bounds.height), context) }
    }

    private func draw(_ text: NSAttributedString, _ size: CGSize, _ rect: CGRect, _ context: CGContext) {
        context.saveGState()
        context.clip(to: rect)
        context.beginTransparencyLayer(auxiliaryInfo: nil)
        text.draw(at: CGPoint(x: rect.minX, y: ((bounds.height - size.height) / 2).rounded()))
        if size.width > rect.width + 0.5, let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceGray(), colors: [CGColor(gray: 0, alpha: 1), CGColor(gray: 0, alpha: 0)] as CFArray, locations: nil) {
            context.setBlendMode(.destinationIn)
            context.drawLinearGradient(gradient, start: CGPoint(x: rect.maxX - Self.fade, y: 0), end: CGPoint(x: rect.maxX, y: 0), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
        }
        context.endTransparencyLayer()
        context.restoreGState()
    }
}
