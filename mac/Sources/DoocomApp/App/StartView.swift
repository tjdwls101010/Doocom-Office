import AppKit
import DesignSystem
import DoocomKit
import QuickLookThumbnailing

/// 앱을 열었을 때의 첫 화면. 하던 일을 잇는 것이 새로 시작하는 것보다 잦아 최근 문서가 먼저다.
@MainActor
final class StartView: Surface {
    struct Recent {
        let url: URL
        let modified: Date?
    }

    /// 새로 만들 수 있는 문서들
    enum Template: CaseIterable {
        case blank, landscape

        var name: String { self == .blank ? "빈 문서" : "빈 문서(가로)" }
        var setup: [EngineOperation] { self == .blank ? [] : [EngineOperation("page.setup", ["at": "s1/p1", "set": ["landscape": true]])] }
    }

    private let recents: [Recent]
    /// 열자마자 글쇠를 받을 곳. 최근 문서가 있으면 그 목록이라 Return으로 바로 연다.
    private(set) var start: NSView?
    var onNew: (Template) -> Void = { _ in }
    var onOpen: () -> Void = {}
    var onRecent: (URL) -> Void = { _ in }

    /// `looks`는 모습을 고른 적이 없는 사람에게만 보일 카드다.
    init(recents: [Recent], looks: NSView? = nil) {
        self.recents = recents
        super.init(Palette.sheet)
        registerForDraggedTypes([.fileURL])
        setFrameSize(NSSize(width: 760, height: looks == nil ? 600 : 740))
        let brand = Brand.current
        Backdrop(solid: Palette.panel).lay(under: self)
        let (side, page) = (Surface(Palette.frame), Surface(Palette.panel))
        let list = RecentList(recents) { [weak self] in self?.onRecent($0) }
        let tiles = row(Template.allCases.map { template in TemplateTile(template) { [weak self] in self?.onNew(template) } } + [spacer()], spacing: Space.medium, align: .top)
        let open = PushButton(recents.isEmpty ? "문서 열기…" : "다른 문서 열기…", isPrimary: true, key: "o") { [weak self] in self?.onOpen() }
        open.keyEquivalentModifierMask = .command
        let (new, known) = ([Label("새 문서", Typeface.title), tiles] as [NSView], [Label("최근 문서", Typeface.title), list] as [NSView])
        // 연 것이 없으면 새로 만드는 것이 먼저다.
        let main = column((looks.map { [$0] } ?? []) + (recents.isEmpty ? new + known : known + new), spacing: Space.medium)
        if let looks { main.setCustomSpacing(Space.huge + Space.tiny, after: looks) }
        main.setCustomSpacing(Space.huge + Space.tiny, after: recents.isEmpty ? tiles : list)
        start = recents.isEmpty ? tiles.arrangedSubviews.first : list.table
        let logo = LogoView(.leaf)
        let name = column([logo, Label(brand.name, .systemFont(ofSize: 19, weight: .semibold)), Label("버전 \(brand.version)", Typeface.label, Palette.secondaryText)], spacing: Space.tiny)
        name.setCustomSpacing(Space.medium, after: logo)
        let notice = Label(brand.independenceNotice, Typeface.caption, Palette.secondaryText, wraps: true)
        notice.preferredMaxLayoutWidth = 176
        let line = Hairline(vertical: true)
        for (view, parent) in [(side, self), (page, self), (line, self), (main, self), (name, side), (notice, side), (open, side)] as [(NSView, NSView)] {
            view.translatesAutoresizingMaskIntoConstraints = false
            parent.addSubview(view)
        }
        for view in [tiles, list] as [NSView] { view.widthAnchor.constraint(equalTo: main.widthAnchor).isActive = true }
        NSLayoutConstraint.activate([
            page.topAnchor.constraint(equalTo: topAnchor), page.bottomAnchor.constraint(equalTo: bottomAnchor), page.leadingAnchor.constraint(equalTo: side.trailingAnchor), page.trailingAnchor.constraint(equalTo: trailingAnchor),
            side.topAnchor.constraint(equalTo: topAnchor), side.bottomAnchor.constraint(equalTo: bottomAnchor), side.leadingAnchor.constraint(equalTo: leadingAnchor), side.widthAnchor.constraint(equalToConstant: 216),
            line.leadingAnchor.constraint(equalTo: side.trailingAnchor), line.topAnchor.constraint(equalTo: topAnchor), line.bottomAnchor.constraint(equalTo: bottomAnchor),
            name.leadingAnchor.constraint(equalTo: side.leadingAnchor, constant: 20), name.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: 44),
            open.leadingAnchor.constraint(equalTo: name.leadingAnchor), open.topAnchor.constraint(equalTo: name.bottomAnchor, constant: 20),
            notice.leadingAnchor.constraint(equalTo: name.leadingAnchor), notice.widthAnchor.constraint(equalToConstant: 176), notice.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -20),
            main.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: 40), main.leadingAnchor.constraint(equalTo: line.trailingAnchor, constant: 24), main.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -24),
            main.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -16),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { DocumentDrop.files(sender.draggingPasteboard).isEmpty ? [] : .copy }
    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool { DocumentDrop.take(DocumentDrop.files(sender.draggingPasteboard)) }
}

extension StartView {
    /// 시험은 Finder를 띄우지 않고 이것을 바꾼다.
    static var reveal: (URL) -> Void = { NSWorkspace.shared.activateFileViewerSelecting([$0]) }

    /// 첫 쪽의 그림. 우리의 훑어보기 확장이 다른 프로세스에서 그리고 시스템이 기억하므로 첫 화면이 문서를 열지 않는다. 그리지 못하면 부르지 않는다.
    static var picture: (URL, CGSize, @escaping @MainActor (NSImage) -> Void) -> Void = { url, size, done in
        let request = QLThumbnailGenerator.Request(fileAt: url, size: size, scale: 2, representationTypes: .thumbnail)
        Task { @MainActor in
            if let own = try? await QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { done(own.nsImage) }
        }
    }
}

/// 새 문서 하나를 뜻하는 작은 종이
@MainActor
private final class TemplateTile: NSButton {
    private let template: StartView.Template
    private let act: () -> Void

    init(_ template: StartView.Template, act: @escaping () -> Void) {
        (self.template, self.act) = (template, act)
        super.init(frame: .zero)
        title = template.name
        isBordered = false
        focusRingType = .exterior
        target = self
        action = #selector(pressed)
        fixed(width: 112, height: 128)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: 112, height: 128) }
    override var acceptsFirstResponder: Bool { true }
    override var canBecomeKeyView: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.control, yRadius: Radius.control)
        (isHighlighted ? Palette.pressed : Palette.hover).setFill()
        shape.fill()
        let size = template == .landscape ? CGSize(width: 78, height: 56) : CGSize(width: 58, height: 78)
        let page = CGRect(x: bounds.midX - size.width / 2, y: 52 - size.height / 2 + 2, width: size.width, height: size.height)
        NSColor.white.setFill()
        page.fill()
        Palette.fieldBorder.setStroke()
        NSBezierPath(rect: page.insetBy(dx: 0.5, dy: 0.5)).stroke()
        let name = NSAttributedString(string: title, attributes: [.font: Typeface.body, .foregroundColor: Palette.text])
        name.draw(at: NSPoint(x: bounds.midX - name.size().width / 2, y: bounds.maxY - 25))
    }

    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.control, yRadius: Radius.control).fill() }
    override var focusRingMaskBounds: NSRect { bounds }
}

@MainActor
private final class RecentList: NSView, NSTableViewDataSource, NSTableViewDelegate, NSMenuItemValidation {
    private let recents: [StartView.Recent]
    private let open: (URL) -> Void
    fileprivate let table = RecentTable()
    /// 첫 쪽의 그림. 한 번 받은 것은 다시 묻지 않는다.
    private var pictures: [Int: NSImage] = [:]
    /// 이름을 잇달아 친 것
    private var typed = ""

    init(_ recents: [StartView.Recent], open: @escaping (URL) -> Void) {
        (self.recents, self.open) = (recents, open)
        super.init(frame: .zero)
        table.addTableColumn(NSTableColumn(identifier: .init("only")))
        (table.headerView, table.rowHeight, table.backgroundColor, table.style, table.intercellSpacing) = (nil, 64, .clear, .plain, .zero)
        (table.dataSource, table.delegate, table.target) = (self, self, self)
        table.doubleAction = #selector(picked)
        table.onKey = { [weak self] in self?.handle($0) ?? false }
        let menu = NSMenu()
        for (title, action) in [("열기", #selector(openClicked)), ("Finder에서 보기", #selector(reveal))] { menu.addItem(withTitle: title, action: action, keyEquivalent: "").target = self }
        table.menu = menu
        table.setAccessibilityLabel("최근 문서")
        let scroll = NSScrollView()
        (scroll.documentView, scroll.hasVerticalScroller, scroll.drawsBackground, scroll.autohidesScrollers) = (table, true, false, true)
        scroll.pin(to: self)
        setContentHuggingPriority(.init(1), for: .vertical)
        if recents.isEmpty {
            scroll.isHidden = true
            let note = Label("아직 연 문서가 없습니다", Typeface.body, Palette.secondaryText)
            note.translatesAutoresizingMaskIntoConstraints = false
            addSubview(note)
            NSLayoutConstraint.activate([note.topAnchor.constraint(equalTo: topAnchor, constant: 8), note.leadingAnchor.constraint(equalTo: leadingAnchor)])
        } else {
            table.selectRowIndexes([0], byExtendingSelection: false)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func picked() { if recents.indices.contains(table.selectedRow) { open(recents[table.selectedRow].url) } }

    // 오른쪽 단추로 누른 줄은 고른 줄과 다를 수 있다.
    @objc private func openClicked() { if recents.indices.contains(table.clickedRow) { open(recents[table.clickedRow].url) } }
    @objc private func reveal() { if recents.indices.contains(table.clickedRow) { StartView.reveal(recents[table.clickedRow].url) } }

    /// 줄이 없는 빈 곳을 눌렀으면 할 일이 없다.
    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool { recents.indices.contains(table.clickedRow) }

    private func handle(_ event: NSEvent) -> Bool {
        if event.keyCode == 0x24 || event.keyCode == 0x4C {
            picked()
            return true
        }
        guard event.modifierFlags.isDisjoint(with: [.command, .control, .option]), let text = event.characters, let scalar = text.unicodeScalars.first, scalar.value > 0x20, scalar.value != 0x7F, !(0xF700...0xF8FF).contains(scalar.value) else { return false }
        typed += text
        // 이어 친 것과 맞는 이름이 없으면 고른 것을 그대로 둔다.
        if let row = Hangul.first(typed: typed, in: recents.map(\.url.lastPathComponent)) {
            table.selectRowIndexes([row], byExtendingSelection: false)
            table.scrollRowToVisible(row)
        }
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(forgetTyped), object: nil)
        perform(#selector(forgetTyped), with: nil, afterDelay: 1, inModes: [.common])
        return true
    }

    @objc private func forgetTyped() { typed = "" }

    func numberOfRows(in tableView: NSTableView) -> Int { recents.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow() }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        let recent = recents[index]
        let icon = NSImageView(image: pictures[index] ?? Icon.symbol("doc.text").image(points: 22))
        icon.contentTintColor = Palette.secondaryText
        icon.imageScaling = .scaleProportionallyDown
        icon.setAccessibilityElement(false)
        icon.fixed(width: 38, height: 52)
        if pictures[index] == nil {
            StartView.picture(recent.url, CGSize(width: 38, height: 52)) { [weak self, weak icon] in
                self?.pictures[index] = $0
                icon?.image = $0
            }
        }
        let name = Label(recent.url.lastPathComponent)
        // 경로를 다 적으면 줄여진 글이 되어 어느 폴더인지 읽을 수 없다. 전체는 도움말에 있다.
        let folder = Label(FileManager.default.displayName(atPath: recent.url.deletingLastPathComponent().path), Typeface.label, Palette.secondaryText)
        for label in [name, folder] { label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal) }
        let date = Label(recent.modified?.formatted(.relative(presentation: .named).locale(Locale(identifier: "ko_KR"))) ?? "", Typeface.label, Palette.secondaryText)
        let names = column([name, folder], spacing: Space.tiny)
        names.setHuggingPriority(.required, for: .vertical)
        let line = row([icon, names, spacer(), date], spacing: 8)
        line.edgeInsets = NSEdgeInsets(top: 0, left: 16, bottom: 0, right: 16)
        line.toolTip = (recent.url.path as NSString).abbreviatingWithTildeInPath
        return line
    }
}

/// 글쇠를 목록이 먼저 본다. 표의 이름 찾기는 입력기를 거치지 않은 한글 낱자를 모른다.
@MainActor
fileprivate final class RecentTable: NSTableView {
    var onKey: (NSEvent) -> Bool = { _ in false }
    override func keyDown(with event: NSEvent) { if !onKey(event) { super.keyDown(with: event) } }
}

/// 첫 화면과 '관하여' 창의 로고. 그림일 뿐이라 화면을 읽어 주는 기능은 지나친다. 이름은 바로 아래에 있다.
@MainActor
final class LogoView: NSView {
    private let logo: Logo

    init(_ logo: Logo, size: CGFloat = 56) {
        self.logo = logo
        super.init(frame: .zero)
        fixed(width: size, height: size)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    // 잎은 틀의 가장자리까지 차지 않는다. 왼쪽 끝을 아래의 이름과 맞춘다.
    override func draw(_ dirtyRect: NSRect) { logo.draw(in: bounds.insetBy(dx: -5, dy: -5)) }
}
