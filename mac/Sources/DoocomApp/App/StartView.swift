import AppKit
import DesignSystem
import DoocomKit

/// 앱을 열거나 ⌘N을 눌렀을 때의 첫 화면: 새 문서와 최근 문서
@MainActor
final class StartView: Surface {
    struct Recent {
        let url: URL
        let modified: Date?
    }

    /// 새로 만들 수 있는 문서들
    struct Template {
        let id: String
        let name: String
        let isWide: Bool
    }

    static let templates = [
        Template(id: "blank", name: "빈 문서", isWide: false), Template(id: "blank-landscape", name: "빈 문서(가로)", isWide: true), Template(id: "report", name: "보고서", isWide: false), Template(id: "notice", name: "공문", isWide: false),
    ]

    private let recents: [Recent]
    /// 만들 수 없는 까닭. 없으면 만들 수 있다.
    private let reason: String?
    var onNew: (String) -> Void = { _ in }
    var onOpen: () -> Void = {}
    var onRecent: (URL) -> Void = { _ in }

    init(recents: [Recent], reason: String?) {
        (self.recents, self.reason) = (recents, reason)
        super.init(Palette.panel)
        setFrameSize(NSSize(width: 760, height: 520))
        let brand = Brand.current
        let side = Surface(Palette.chrome)
        let list = RecentList(recents) { [weak self] in self?.onRecent($0) }
        let tiles = row(Self.templates.map { template in TemplateTile(template, isEnabled: reason == nil) { [weak self] in self?.onNew(template.id) } } + [spacer()], spacing: Space.medium, align: .top)
        let note = reason.map { [Label($0, Typeface.label, Palette.secondaryText)] } ?? []
        let open = PushButton("다른 문서 열기…", isPrimary: true, key: "o") { [weak self] in self?.onOpen() }
        open.keyEquivalentModifierMask = .command
        let main = column([Label("새 문서", Typeface.title), tiles] + note + [Label("최근 문서", Typeface.title), list], spacing: Space.medium)
        main.setCustomSpacing(Space.huge + Space.tiny, after: main.arrangedSubviews[note.isEmpty ? 1 : 2])
        let name = column([Label(brand.name, .systemFont(ofSize: 19, weight: .semibold)), Label("버전 \(brand.version)", Typeface.label, Palette.secondaryText)], spacing: 3)
        let notice = Label(brand.independenceNotice, Typeface.caption, Palette.secondaryText, wraps: true)
        notice.preferredMaxLayoutWidth = 176
        let line = Hairline(vertical: true)
        for (view, parent) in [(side, self), (line, self), (main, self), (name, side), (notice, side), (open, side)] as [(NSView, NSView)] {
            view.translatesAutoresizingMaskIntoConstraints = false
            parent.addSubview(view)
        }
        for view in [tiles, list] as [NSView] { view.widthAnchor.constraint(equalTo: main.widthAnchor).isActive = true }
        NSLayoutConstraint.activate([
            side.topAnchor.constraint(equalTo: topAnchor), side.bottomAnchor.constraint(equalTo: bottomAnchor), side.leadingAnchor.constraint(equalTo: leadingAnchor), side.widthAnchor.constraint(equalToConstant: 216),
            line.leadingAnchor.constraint(equalTo: side.trailingAnchor), line.topAnchor.constraint(equalTo: topAnchor), line.bottomAnchor.constraint(equalTo: bottomAnchor),
            name.leadingAnchor.constraint(equalTo: side.leadingAnchor, constant: 20), name.topAnchor.constraint(equalTo: side.topAnchor, constant: 44),
            open.leadingAnchor.constraint(equalTo: name.leadingAnchor), open.topAnchor.constraint(equalTo: name.bottomAnchor, constant: 20),
            notice.leadingAnchor.constraint(equalTo: name.leadingAnchor), notice.widthAnchor.constraint(equalToConstant: 176), notice.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -20),
            main.topAnchor.constraint(equalTo: topAnchor, constant: 40), main.leadingAnchor.constraint(equalTo: line.trailingAnchor, constant: 24), main.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -24),
            main.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -16),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }
}

/// 새 문서 하나를 뜻하는 작은 종이
@MainActor
private final class TemplateTile: NSButton {
    private let template: StartView.Template
    private let act: () -> Void

    init(_ template: StartView.Template, isEnabled: Bool, act: @escaping () -> Void) {
        (self.template, self.act) = (template, act)
        super.init(frame: .zero)
        title = template.name
        isBordered = false
        focusRingType = .exterior
        self.isEnabled = isEnabled
        target = self
        action = #selector(pressed)
        fixed(width: 112, height: 128)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func pressed() { act() }
    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: 112, height: 128) }
    override var acceptsFirstResponder: Bool { isEnabled }
    override var canBecomeKeyView: Bool { isEnabled }

    override func draw(_ dirtyRect: NSRect) {
        let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Radius.card, yRadius: Radius.card)
        (isHighlighted ? Palette.pressed : Palette.hover).setFill()
        shape.fill()
        let size = template.isWide ? CGSize(width: 78, height: 56) : CGSize(width: 58, height: 78)
        let page = CGRect(x: bounds.midX - size.width / 2, y: 52 - size.height / 2 + 2, width: size.width, height: size.height)
        NSColor.white.withAlphaComponent(isEnabled ? 1 : 0.55).setFill()
        page.fill()
        Palette.fieldBorder.setStroke()
        NSBezierPath(rect: page.insetBy(dx: 0.5, dy: 0.5)).stroke()
        NSColor(white: 0.70, alpha: isEnabled ? 1 : 0.5).setFill()
        switch template.id {
        case "report":
            CGRect(x: page.midX - 15, y: page.minY + 10, width: 30, height: 4).fill()
            for row in 0..<7 { CGRect(x: page.minX + 8, y: page.minY + 22 + CGFloat(row) * 7, width: row % 3 == 0 ? 20 : 42, height: 2).fill() }
        case "notice":
            CGRect(x: page.midX - 18, y: page.minY + 8, width: 36, height: 3).fill()
            for row in 0..<3 { CGRect(x: page.minX + 8, y: page.minY + 18 + CGFloat(row) * 6, width: 26, height: 2).fill() }
            CGRect(x: page.minX + 6, y: page.minY + 37, width: page.width - 12, height: 1).fill()
            for row in 0..<3 { CGRect(x: page.minX + 8, y: page.minY + 43 + CGFloat(row) * 6, width: 42, height: 2).fill() }
            CGRect(x: page.midX - 13, y: page.maxY - 12, width: 26, height: 4).fill()
        default: break
        }
        let name = NSAttributedString(string: title, attributes: [.font: Typeface.body, .foregroundColor: isEnabled ? Palette.text : Palette.disabledText])
        name.draw(at: NSPoint(x: bounds.midX - name.size().width / 2, y: bounds.maxY - 25))
    }

    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: Radius.card, yRadius: Radius.card).fill() }
    override var focusRingMaskBounds: NSRect { bounds }
}

@MainActor
private final class RecentList: NSView, NSTableViewDataSource, NSTableViewDelegate {
    private let recents: [StartView.Recent]
    private let open: (URL) -> Void
    private let table = NSTableView()

    init(_ recents: [StartView.Recent], open: @escaping (URL) -> Void) {
        (self.recents, self.open) = (recents, open)
        super.init(frame: .zero)
        table.addTableColumn(NSTableColumn(identifier: .init("only")))
        (table.headerView, table.rowHeight, table.backgroundColor, table.style, table.intercellSpacing) = (nil, 44, .clear, .plain, .zero)
        (table.dataSource, table.delegate, table.target) = (self, self, self)
        table.doubleAction = #selector(picked)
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
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    @objc private func picked() { if recents.indices.contains(table.selectedRow) { open(recents[table.selectedRow].url) } }

    override func keyDown(with event: NSEvent) { if event.keyCode == 0x24 { picked() } else { super.keyDown(with: event) } }

    func numberOfRows(in tableView: NSTableView) -> Int { recents.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow() }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        let recent = recents[index]
        let icon = NSImageView(image: Icon.symbol("doc.text").image(points: 17))
        icon.contentTintColor = Palette.secondaryText
        icon.fixed(width: 26, height: 26)
        let name = Label(recent.url.lastPathComponent)
        let folder = Label((recent.url.deletingLastPathComponent().path as NSString).abbreviatingWithTildeInPath, Typeface.label, Palette.secondaryText)
        folder.lineBreakMode = .byTruncatingMiddle
        for label in [name, folder] { label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal) }
        let date = Label(recent.modified?.formatted(.relative(presentation: .named).locale(Locale(identifier: "ko_KR"))) ?? "", Typeface.label, Palette.secondaryText)
        let names = column([name, folder], spacing: 1)
        names.setHuggingPriority(.required, for: .vertical)
        let line = row([icon, names, spacer(), date], spacing: 8)
        line.edgeInsets = NSEdgeInsets(top: 0, left: 0, bottom: 0, right: 16)
        return line
    }
}
