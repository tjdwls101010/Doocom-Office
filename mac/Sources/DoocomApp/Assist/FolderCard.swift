import AppKit
import DesignSystem
import DoocomKit

/// 붙인 폴더의 목록. 무엇이 가는지 보고, 보이지 않을 파일을 끈다. 끄고 켠 것은 다음에 보내는 요청부터다.
@MainActor
final class FolderCard: NSView, NSTableViewDataSource, NSTableViewDelegate {
    static let width: CGFloat = 340
    private static let tallest: CGFloat = 300
    private let folder: AssistFolder
    private(set) var listing: FolderListing
    private let table = FileTable()
    private let count = Label("", Typeface.body, Palette.secondaryText)
    private let note = Label("", Typeface.label, Palette.secondaryText, wraps: true)
    private lazy var all = CheckBox("모두") { [weak self] in self?.turnAll($0) }
    private var timer: Timer?
    /// 켜 둔 파일의 수가 달라졌다.
    var onChange: () -> Void = {}

    init(_ folder: AssistFolder) {
        self.folder = folder
        listing = folder.listing
        super.init(frame: .zero)
        let title = Label(listing.name, Typeface.strong, Palette.text)
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        title.toolTip = listing.name
        let told = Label("켜 둔 파일의 이름, 종류, 크기, 수정일이 먼저 전송됩니다. 내용은 AI가 읽은 파일만 전송됩니다.", Typeface.label, Palette.secondaryText, wraps: true)
        let column = NSTableColumn(identifier: .init("only"))
        table.addTableColumn(column)
        (table.headerView, table.backgroundColor, table.style, table.intercellSpacing) = (nil, .clear, .plain, .zero)
        (table.dataSource, table.delegate, table.rowHeight, table.columnAutoresizingStyle) = (self, self, Height.control, .firstColumnOnlyAutoresizingStyle)
        table.setAccessibilityLabel("폴더의 파일")
        table.onTurn = { [weak self] in self?.turnSelected() }
        let scroll = NSScrollView()
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (table, true, false, true)
        let height = min(Self.tallest, CGFloat(listing.files.count) * Height.control)
        all.allowsMixedState = true
        let head = row([title, spacer(), count])
        let stack = DesignSystem.column([head, told, all, scroll, note], spacing: Space.small)
        stack.edgeInsets = NSEdgeInsets(top: Space.large, left: Space.large, bottom: Space.large, right: Space.large)
        stack.setCustomSpacing(Space.medium, after: told)
        stack.setCustomSpacing(2, after: all)
        stack.pin(to: self)
        for own in [told, note] { own.preferredMaxLayoutWidth = Self.width - Space.large * 2 }
        for own in [head, told, scroll, note] as [NSView] { own.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -Space.large * 2).isActive = true }
        NSLayoutConstraint.activate([widthAnchor.constraint(equalToConstant: Self.width), scroll.heightAnchor.constraint(equalToConstant: height)])
        show()
        // 뒤에서 글을 읽는 동안 남은 수와 읽지 못한 까닭이 따라온다.
        guard listing.waiting > 0 else { return }
        let own = Timer(timeInterval: 0.4, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.follow() } }
        RunLoop.main.add(own, forMode: .common)
        timer = own
    }

    private func follow() {
        renew()
        if window == nil || listing.waiting == 0 { timer?.invalidate() }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil { timer?.invalidate() } else { FocusOrder.link(self) }
    }

    func renew() {
        let old = listing
        listing = folder.listing
        guard listing != old else { return }
        show()
        // 줄을 새로 만들면 초점과 VoiceOver가 보던 곳을 잃는다. 있는 줄만 고친다.
        for (index, own) in listing.files.enumerated() where own != old.files[index] { (table.view(atColumn: 0, row: index, makeIfNecessary: false) as? FileRow)?.show(own) }
    }

    private func turnSelected() {
        guard listing.files.indices.contains(table.selectedRow), listing.files[table.selectedRow].trouble == nil else { return NSSound.beep() }
        turn(table.selectedRow, !listing.files[table.selectedRow].isOn)
    }

    private var usable: [FolderListing.File] { listing.files.filter { $0.trouble == nil } }

    private func show() {
        let on = usable.filter(\.isOn).count
        count.stringValue = on == listing.files.count ? "파일 \(on.formatted())개" : "파일 \(listing.files.count.formatted())개 가운데 \(on.formatted())개"
        all.state = on == usable.count ? .on : on == 0 ? .off : .mixed
        note.stringValue = Self.told(listing)
        note.isHidden = note.stringValue.isEmpty
    }

    /// 들지 않은 것과 아직 읽지 못한 것
    static func told(_ own: FolderListing) -> String {
        let names: [FolderListing.Reason: String] = [.unknown: "붙일 수 없는 형식", .large: "20MB가 넘는 파일", .link: "다른 곳을 가리키는 링크", .package: "앱 또는 패키지", .notHere: "다운로드하지 않은 iCloud 파일", .unreadable: "읽을 권한이 없는 것", .deep: "다섯 단계보다 깊은 폴더", .locked: "암호 문서"]
        let left = own.leftOut.map { "\(names[$0.why] ?? "") \($0.count.formatted())개" }.joined(separator: ", ")
        return [own.waiting > 0 ? "파일을 읽는 중입니다. \(own.waiting.formatted())개 남았습니다. 기다리지 않고 요청할 수 있습니다." : nil, own.isCut ? "파일이 많아 처음 \(own.files.count.formatted())개만 포함했습니다." : nil, left.isEmpty ? nil : "제외됨: \(left)"].compactMap { $0 }.joined(separator: "\n")
    }

    private func turn(_ index: Int, _ isOn: Bool) {
        folder.turn(index, on: isOn)
        renew()
        onChange()
    }

    private func turnAll(_ isOn: Bool) {
        // 섞인 것을 누르면 모두 켠다.
        let isOn = all.state != .off
        for (index, own) in listing.files.enumerated() where own.trouble == nil { folder.turn(index, on: isOn) }
        renew()
        onChange()
    }

    func numberOfRows(in tableView: NSTableView) -> Int { listing.files.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow(inset: 0) }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        let own = FileRow { [weak self] in self?.turn(index, $0) }
        own.show(listing.files[index])
        return own
    }
}

/// 글쇠로는 ↑↓로 고르고 스페이스로 끄고 켠다. 줄마다의 상자까지 Tab으로 다니면 파일 수백 개를 지나야 한다.
@MainActor
private final class FileTable: NSTableView {
    var onTurn: () -> Void = {}

    override func keyDown(with event: NSEvent) { if event.charactersIgnoringModifiers == " " { onTurn() } else { super.keyDown(with: event) } }

    /// 글쇠로 들어왔는데 고른 줄이 없으면 어디에 있는지 보이지 않는다.
    override func becomeFirstResponder() -> Bool {
        if selectedRow < 0, numberOfRows > 0 { selectRowIndexes([0], byExtendingSelection: false) }
        return super.becomeFirstResponder()
    }
}

/// 파일 하나
@MainActor
private final class FileRow: NSView {
    private let box: CheckBox
    private let side = Label("", Typeface.label, Palette.secondaryText)

    init(_ onTurn: @escaping @MainActor (Bool) -> Void) {
        box = CheckBox("", change: onTurn)
        super.init(frame: .zero)
        box.refusesFirstResponder = true
        // 하위 폴더의 긴 경로는 가운데를 줄인다. 앞의 폴더와 뒤의 이름이 모두 보여야 가린다.
        box.lineBreakMode = .byTruncatingMiddle
        box.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        box.setContentHuggingPriority(.defaultLow, for: .horizontal)
        side.setContentCompressionResistancePriority(.required, for: .horizontal)
        row([box, spacer(), side]).pin(to: self)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    func show(_ own: FolderListing.File) {
        box.title = own.path
        (box.state, box.isEnabled) = (own.isOn && own.trouble == nil ? .on : .off, own.trouble == nil)
        box.toolTip = own.trouble.map { "\(own.path)\n\($0)" } ?? own.path
        box.setAccessibilityHelp(own.trouble)
        (side.stringValue, side.toolTip) = (own.trouble == nil ? Self.size(own.size) : "읽을 수 없음", own.trouble)
    }

    private static func size(_ bytes: Int) -> String { bytes < 1 << 20 ? "\(max(1, bytes >> 10))KB" : "\((Double(bytes) / Double(1 << 20)).formatted(.number.precision(.fractionLength(1))))MB" }
}
