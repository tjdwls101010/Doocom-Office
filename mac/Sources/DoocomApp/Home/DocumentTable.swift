import AppKit
import DesignSystem

/// 목록에 놓이는 문서 하나
struct DocumentEntry: Equatable {
    let file: URL
    var modified: Date?
    /// 지우거나 옮겨 그 자리에 없다.
    var isMissing = false

    /// 문서를 열지 않고 아는 것만 읽는다.
    init(reading file: URL) {
        self.file = file
        // 경로 객체가 전에 읽은 값을 쥐고 있을 수 있어 새로 만든다.
        let values = try? URL(filePath: file.path).resourceValues(forKeys: [.contentModificationDateKey])
        (modified, isMissing) = (values?.contentModificationDate, values == nil)
    }

    init(file: URL, modified: Date?, isMissing: Bool = false) { (self.file, self.modified, self.isMissing) = (file, modified, isMissing) }

    @MainActor var name: String { FileRename.shown(file.lastPathComponent) }
    /// 경로를 다 적으면 줄여진 글이 되어 어느 폴더인지 읽을 수 없다. 전체는 도움말에 있다.
    var place: String { FileManager.default.displayName(atPath: file.deletingLastPathComponent().path) }

    /// Finder처럼 적는다. '3분 전'은 화면을 켜 두면 틀린 말이 된다.
    func told(now: Date = .now, _ calendar: Calendar = .current) -> String {
        guard let modified else { return "" }
        let korean = Locale(identifier: "ko_KR")
        let time = modified.formatted(Date.FormatStyle(date: .omitted, time: .shortened, locale: korean, calendar: calendar, timeZone: calendar.timeZone))
        if calendar.isDate(modified, inSameDayAs: now) { return "오늘 \(time)" }
        if let before = calendar.date(byAdding: .day, value: -1, to: now), calendar.isDate(modified, inSameDayAs: before) { return "어제 \(time)" }
        let day = calendar.dateComponents([.year, .month, .day], from: modified)
        let isThisYear = day.year == calendar.component(.year, from: now)
        return (isThisYear ? "" : "\(day.year ?? 0)년 ") + "\(day.month ?? 0)월 \(day.day ?? 0)일"
    }
}

/// 문서의 목록: 첫 쪽의 그림과 이름, 위치, 수정일. 머리글을 누르면 차례가 바뀌고, 같은 것을 세 번째 누르면 원래 차례로 돌아온다.
@MainActor
final class DocumentTable: NSView {
    private enum Column: String, CaseIterable {
        case name, place, modified
        var title: String { switch self { case .name: "이름"; case .place: "위치"; case .modified: "수정일" } }
        var width: CGFloat { switch self { case .name: 300; case .place: 150; case .modified: 130 } }
    }

    let list = NamedList()
    var onOpen: ([URL]) -> Void = { _ in }
    /// 목록에서 뺀다. 파일은 그대로다.
    var onRemove: ([URL]) -> Void = { _ in }
    /// 받은 차례
    private var entries: [DocumentEntry] = []
    /// 보이는 차례
    private(set) var shown: [DocumentEntry] = []
    private let pictures = FirstPages()

    init(_ name: String) {
        super.init(frame: .zero)
        list.tableColumns.forEach(list.removeTableColumn)
        for own in Column.allCases {
            let column = NSTableColumn(identifier: .init(own.rawValue))
            (column.headerCell, column.width, column.minWidth) = (HeadCell(textCell: own.title), own.width, own == .place ? 80 : 124)
            // 날짜는 새것부터 보는 일이 많다.
            column.sortDescriptorPrototype = NSSortDescriptor(key: own.rawValue, ascending: own != .modified)
            list.addTableColumn(column)
        }
        (list.headerView, list.cornerView) = (NSTableHeaderView(), nil)
        (list.rowHeight, list.allowsMultipleSelection, list.allowsColumnReordering, list.columnAutoresizingStyle) = (44, true, false, .firstColumnOnlyAutoresizingStyle)
        list.setAccessibilityLabel(name)
        list.onPickAll = { [weak self] rows in self.map { own in own.onOpen(rows.map { own.shown[$0].file }) } }
        (list.dataSource, list.delegate) = (self, self)
        let menu = NSMenu()
        menu.delegate = self
        list.menu = menu
        list.inScroll().pin(to: self)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 새로 받은 목록을 보인다. 고른 문서와 굴려 둔 자리는 그대로다.
    func show(_ entries: [DocumentEntry]) {
        guard entries != self.entries else { return }
        self.entries = entries
        arrange()
    }

    private func arrange() {
        let chosen = Set(list.selectedRowIndexes.filter(shown.indices.contains).map { shown[$0].file })
        shown = entries
        if let sort = list.sortDescriptors.first, let column = sort.key.flatMap(Column.init) {
            // 같은 것끼리는 받은 차례를 지킨다.
            shown = entries.enumerated().sorted { one, other in
                let order = Self.compare(one.element, other.element, by: column)
                return order == .orderedSame ? one.offset < other.offset : (order == .orderedAscending) == sort.ascending
            }.map(\.element)
        }
        list.names = shown.map(\.name)
        list.reloadData()
        let rows = IndexSet(shown.indices.filter { chosen.contains(shown[$0].file) })
        if !shown.isEmpty { list.selectRowIndexes(rows.isEmpty ? [0] : rows, byExtendingSelection: false) }
    }

    private static func compare(_ one: DocumentEntry, _ other: DocumentEntry, by column: Column) -> ComparisonResult {
        switch column {
        case .name: one.name.localizedStandardCompare(other.name)
        case .place: one.place.localizedStandardCompare(other.place)
        case .modified: (one.modified ?? .distantPast).compare(other.modified ?? .distantPast)
        }
    }

    override func layout() {
        // 좁으면 이름이 먼저다.
        list.tableColumn(withIdentifier: .init(Column.place.rawValue))?.isHidden = bounds.width < 480
        super.layout()
        list.sizeToFit()
    }

    /// 오른쪽 단추로 누른 줄이 고른 것 가운데 있으면 고른 것 모두, 아니면 그 줄 하나다.
    private var targets: [DocumentEntry] {
        let row = list.clickedRow
        return (row < 0 || list.selectedRowIndexes.contains(row) ? list.selectedRowIndexes : [row]).filter(shown.indices.contains).map { shown[$0] }
    }
}

extension DocumentTable: NSTableViewDataSource, NSTableViewDelegate, NSMenuDelegate {
    func numberOfRows(in tableView: NSTableView) -> Int { shown.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow(inset: 0) }

    func tableView(_ tableView: NSTableView, sortDescriptorsDidChange old: [NSSortDescriptor]) {
        let (now, before) = (list.sortDescriptors.first, old.first)
        let first = now.flatMap { own in list.tableColumns.first { $0.identifier.rawValue == own.key }?.sortDescriptorPrototype?.ascending }
        if let now, let before, now.key == before.key, now.ascending == first, before.ascending != first { list.sortDescriptors = [] }
        arrange()
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        let own = shown[index]
        let help = (own.file.path as NSString).abbreviatingWithTildeInPath
        switch tableColumn.flatMap({ Column(rawValue: $0.identifier.rawValue) }) {
        case .name: return NameCell(own, pictures, help: own.isMissing ? "파일을 찾을 수 없습니다: \(help)" : help)
        case .place: return TextCell(own.place, help: help)
        case .modified: return TextCell(own.isMissing ? "파일 없음" : own.told(), help: own.modified?.formatted(date: .long, time: .shortened))
        case nil: return nil
        }
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        let all = targets
        let there = all.filter { !$0.isMissing }.map(\.file)
        menu.removeAllItems()
        menu.autoenablesItems = false
        guard !all.isEmpty else { return }
        menu.addItem(ActItem("열기") { [weak self] in self?.onOpen(there) })
        menu.addItem(ActItem("Finder에서 보기") { FileLook.reveal(there) })
        menu.items.forEach { $0.isEnabled = !there.isEmpty }
        menu.addItem(.separator())
        menu.addItem(ActItem("목록에서 제거") { [weak self] in self?.onRemove(all.map(\.file)) })
    }
}

/// 머리글의 글이 아래의 그림과 글이 시작하는 데서 시작한다.
private final class HeadCell: NSTableHeaderCell {
    override func drawInterior(withFrame cellFrame: NSRect, in controlView: NSView) { super.drawInterior(withFrame: CGRect(x: cellFrame.minX + Space.small - 2, y: cellFrame.minY, width: cellFrame.width - Space.small, height: cellFrame.height), in: controlView) }
}

/// 첫 쪽의 그림들. 줄의 번호가 아니라 파일의 자리와 고친 때로 기억해, 차례가 바뀌거나 문서를 고쳐도 다른 그림이 붙지 않는다.
@MainActor
fileprivate final class FirstPages {
    struct Key: Hashable {
        let file: URL
        let modified: Date?
    }

    private var known: [Key: NSImage] = [:]

    subscript(_ key: Key) -> NSImage? { known[key] }

    func ask(_ key: Key, _ size: CGSize, done: @escaping @MainActor (NSImage) -> Void) -> @MainActor () -> Void {
        FileLook.picture(key.file, size) { [weak self] in
            // 고친 문서의 앞 그림은 다시 쓰이지 않는다.
            self?.known = self?.known.filter { $0.key.file != key.file } ?? [:]
            self?.known[key] = $0
            done($0)
        }
    }
}

/// 첫 쪽의 그림과 이름
@MainActor
final class NameCell: NSTableCellView {
    private static let picture = CGSize(width: 26, height: 36)
    private let key: FirstPages.Key
    private let pictures: FirstPages
    private let icon: PagePicture
    private let isMissing: Bool
    private var stop: (@MainActor () -> Void)?

    fileprivate init(_ own: DocumentEntry, _ pictures: FirstPages, help: String) {
        (key, self.pictures, isMissing) = (.init(file: own.file, modified: own.modified), pictures, own.isMissing)
        icon = PagePicture(pictures[key])
        super.init(frame: .zero)
        icon.contentTintColor = own.isMissing ? Palette.disabledText : Palette.secondaryText
        icon.alphaValue = own.isMissing ? 0.5 : 1
        icon.fixed(width: Self.picture.width, height: Self.picture.height)
        let name = Label(own.name, Typeface.reading, own.isMissing ? Palette.disabledText : Palette.text)
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        // 줄여도 확장자가 남는다.
        name.lineBreakMode = .byTruncatingMiddle
        textField = name
        toolTip = help
        let line = DesignSystem.row([icon, name, spacer()], spacing: Space.medium)
        line.pin(to: self, insets: NSEdgeInsets(top: 0, left: Space.small, bottom: 0, right: Space.small))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 화면에 있는 동안만 그림을 청한다. 빨리 굴리면 지나간 줄의 것까지 그리느라 보이는 줄이 늦어진다.
    override func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        NSObject.cancelPreviousPerformRequests(withTarget: self)
        stop?()
        stop = nil
        guard superview != nil, !isMissing, pictures[key] == nil else { return }
        ask()
        // 업데이트한 바로 뒤에는 시스템이 우리의 훑어보기 확장을 아직 모른다. 한 번 더 청한다.
        perform(#selector(ask), with: nil, afterDelay: Self.patience, inModes: [.common])
    }

    static var patience: TimeInterval = 3

    @objc private func ask() {
        guard pictures[key] == nil else { return }
        stop?()
        stop = pictures.ask(key, Self.picture) { [weak self] in self?.icon.show($0) }
    }
}

/// 첫 쪽의 그림. 아직 없으면 문서 표시다. 이름이 바로 옆에 있어 화면을 읽어 주는 기능은 지나친다.
@MainActor
private final class PagePicture: NSImageView {
    private var isPage = false

    init(_ page: NSImage?) {
        super.init(frame: .zero)
        imageScaling = .scaleProportionallyDown
        image = Icon.symbol("doc.text").image(points: 18)
        cell?.setAccessibilityElement(false)
        page.map(show)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func show(_ page: NSImage) { (isPage, image) = (true, page) }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        guard isPage, let size = image?.size, size.width > 0, size.height > 0 else { return }
        // 흰 종이가 밝은 바탕에 묻히지 않게 둘레를 긋는다.
        let scale = min(1, bounds.width / size.width, bounds.height / size.height)
        let page = CGRect(x: bounds.midX - size.width * scale / 2, y: bounds.midY - size.height * scale / 2, width: size.width * scale, height: size.height * scale)
        Palette.fieldBorder.setStroke()
        NSBezierPath(rect: page.insetBy(dx: 0.5, dy: 0.5)).stroke()
    }
}

@MainActor
private final class TextCell: NSTableCellView {
    init(_ text: String, help: String?) {
        super.init(frame: .zero)
        let own = Label(text, Typeface.body, Palette.secondaryText)
        own.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        own.translatesAutoresizingMaskIntoConstraints = false
        addSubview(own)
        (textField, toolTip) = (own, help)
        NSLayoutConstraint.activate([own.centerYAnchor.constraint(equalTo: centerYAnchor), own.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Space.small - 2), own.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -Space.tiny)])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }
}
