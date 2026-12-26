import AppKit
import DesignSystem
import DoocomKit

/// 첫 화면의 창에 번갈아 놓이는 화면. 열자마자 글쇠를 받을 곳을 안다.
@MainActor
protocol OpeningScreen: NSView {
    var start: NSView? { get }
}

/// 템플릿을 고르는 화면. 제 글이 들어갈 모양인지 보고 바로 시작하는 곳이라 종이 한 장이 주인공이다.
@MainActor
final class TemplateGallery: Surface, OpeningScreen {
    /// 목록의 한 줄: 묶음의 이름이거나 템플릿이다.
    private enum Line {
        case group(String)
        case template(Template)
        var template: Template? { if case .template(let own) = self { own } else { nil } }
    }

    private let lines: [Line]
    private let table = NamedList()
    private lazy var desk = PaperDesk { [weak self] in self?.table.pickSelected() }
    /// 연 템플릿들. 화살표로 넘길 때 기다리지 않게 다 열어 두고, 창이 닫히면 놓는다.
    private var opened: [String: TemplatePreview] = [:]
    private var isClosed = false
    private let onStart: (Template) -> Void
    private let onLeave: () -> Void
    var start: NSView? { table }

    /// `returns`가 거짓이면 돌아갈 첫 화면이 없다. 그때 `onLeave`는 창을 닫는 일이다.
    init(_ templates: [Template] = Template.all, returns: Bool, onStart: @escaping (Template) -> Void, onLeave: @escaping () -> Void) {
        var groups: [String] = []
        for own in templates where !groups.contains(own.group) { groups.append(own.group) }
        lines = groups.flatMap { group in [.group(group)] + templates.filter { $0.group == group }.map(Line.template) }
        (self.onStart, self.onLeave) = (onStart, onLeave)
        super.init(Palette.sheet)
        setFrameSize(NSSize(width: 760, height: 600))
        Backdrop(solid: Palette.chrome).lay(under: self)
        let (side, line) = (Surface(Palette.frame), Hairline(vertical: true))
        let back = ToolButton("템플릿", icon: .symbol("chevron.left"), look: .named) { [weak self] _ in self?.onLeave() }
        back.takesFocus = true
        back.setAccessibilityLabel("첫 화면으로 돌아가기")
        let name: NSView = returns ? back : row([Label("템플릿")])
        table.names = lines.map { $0.template?.name ?? "" }
        table.onPick = { [weak self] in self?.lines[$0].template.map { self?.onStart($0) } }
        table.onKey = { [weak self] in self?.handle($0) ?? false }
        (table.dataSource, table.delegate) = (self, self)
        table.setAccessibilityLabel("템플릿")
        let list = table.inScroll()
        for (view, parent) in [(side, self), (desk, self), (line, self), (name, side), (list, side)] as [(NSView, NSView)] {
            view.translatesAutoresizingMaskIntoConstraints = false
            parent.addSubview(view)
        }
        NSLayoutConstraint.activate([
            side.topAnchor.constraint(equalTo: topAnchor), side.bottomAnchor.constraint(equalTo: bottomAnchor), side.leadingAnchor.constraint(equalTo: leadingAnchor), side.widthAnchor.constraint(equalToConstant: 286),
            line.leadingAnchor.constraint(equalTo: side.trailingAnchor), line.topAnchor.constraint(equalTo: topAnchor), line.bottomAnchor.constraint(equalTo: bottomAnchor),
            desk.topAnchor.constraint(equalTo: topAnchor), desk.bottomAnchor.constraint(equalTo: bottomAnchor), desk.leadingAnchor.constraint(equalTo: line.trailingAnchor), desk.trailingAnchor.constraint(equalTo: trailingAnchor),
            // 제목 막대에 걸친 단추는 눌리지 않는다. 그 아래에서 시작한다.
            name.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: Space.small), name.leadingAnchor.constraint(equalTo: side.leadingAnchor, constant: returns ? Space.medium : Space.large),
            name.heightAnchor.constraint(equalToConstant: Height.control), list.topAnchor.constraint(equalTo: name.bottomAnchor), list.leadingAnchor.constraint(equalTo: side.leadingAnchor), list.trailingAnchor.constraint(equalTo: side.trailingAnchor), list.bottomAnchor.constraint(equalTo: side.bottomAnchor),
        ])
        if let first = lines.firstIndex(where: { $0.template != nil }) { table.selectRowIndexes([first], byExtendingSelection: false) }
        for own in templates { TemplatePreview.load(own, height: TemplatePictures.height) { [weak self] in self?.keep($0, own) } }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    private var chosen: Template? { lines.indices.contains(table.selectedRow) ? lines[table.selectedRow].template : nil }

    private func keep(_ preview: TemplatePreview, _ own: Template) {
        guard !isClosed else { return }
        opened[own.key] = preview
        if TemplatePictures.keep(preview, own), let row = lines.firstIndex(where: { $0.template == own }) { table.reloadData(forRowIndexes: [row], columnIndexes: [0]) }
        if own == chosen { showChosen() }
    }

    /// 아직 열지 못했으면 빈 종이다. 앞에서 고른 것을 두면, 보이는 것과 다른 템플릿으로 시작하게 된다.
    private func showChosen() { if let chosen { desk.show(opened[chosen.key]?.session, chosen) } }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self, name: NSWindow.willCloseNotification, object: nil)
        if let window { NotificationCenter.default.addObserver(self, selector: #selector(letGo), name: NSWindow.willCloseNotification, object: window) } else { letGo() }
    }

    /// 닫힌 창도 앱이 갖고 있다. 연 템플릿까지 남기지 않는다.
    @objc private func letGo() {
        (isClosed, opened) = (true, [:])
        desk.show(nil, nil)
    }

    /// 위아래는 템플릿, 좌우는 쪽이다. 초점이 단추에 있어도 같다.
    private func handle(_ event: NSEvent) -> Bool {
        guard event.modifierFlags.isDisjoint(with: [.command, .control, .option]) else { return false }
        switch event.keyCode {
        case 0x35: onLeave()
        case 0x7B: desk.turn(-1)
        case 0x7C: desk.turn(1)
        case 0x7E: choose(after: -1)
        case 0x7D: choose(after: 1)
        default: return false
        }
        return true
    }

    private func choose(after step: Int) {
        var row = table.selectedRow + step
        while lines.indices.contains(row), lines[row].template == nil { row += step }
        guard lines.indices.contains(row) else { return }
        table.selectRowIndexes([row], byExtendingSelection: false)
        table.scrollRowToVisible(row)
    }

    override func keyDown(with event: NSEvent) { if !handle(event) { super.keyDown(with: event) } }
}

extension TemplateGallery: NSTableViewDataSource, NSTableViewDelegate {
    func numberOfRows(in tableView: NSTableView) -> Int { lines.count }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { SoftRow() }
    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool { lines[row].template != nil }
    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat { lines[row].template == nil ? 34 : 64 }
    func tableViewSelectionDidChange(_ notification: Notification) { showChosen() }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        switch lines[index] {
        case .template(let own): return NamedList.line(own.name, own.about, picture: TemplatePictures.known[own.key]).0
        case .group(let name):
            let line = row([Label(name, .systemFont(ofSize: 11, weight: .semibold), Palette.secondaryText)], align: .lastBaseline)
            line.edgeInsets = NSEdgeInsets(top: 10, left: 16, bottom: 0, right: 16)
            return line
        }
    }
}

/// 템플릿의 첫 쪽들. 앱이 켜진 동안 한 번만 그린다.
@MainActor
enum TemplatePictures {
    /// 가장 크게 놓이는 자리의 두 배(픽셀)
    static let height = 160
    private(set) static var known: [String: NSImage] = [:]

    /// 처음 보는 것이면 참이다.
    @discardableResult
    static func keep(_ preview: TemplatePreview, _ own: Template) -> Bool {
        guard known[own.key] == nil, let picture = preview.picture else { return false }
        known[own.key] = NSImage(cgImage: picture, size: NSSize(width: CGFloat(picture.width) / 2, height: CGFloat(picture.height) / 2))
        return true
    }

    /// 첫 화면의 칸에 겹쳐 놓는 셋. 가운데 것이 맨 위다.
    private static let pile: [(key: String, shift: CGFloat, turn: CGFloat)] = [("plan", -46, -5), ("official-letter", 46, 5), ("short-report", 0, 0)]

    /// 첫 화면이 뜨는 것을 기다리게 하지 않는다. 하나씩 그려질 때마다 `done`을 부른다.
    static func loadPile(_ done: @escaping @MainActor () -> Void) {
        let missing = Template.all.filter { own in known[own.key] == nil && pile.contains { $0.key == own.key } }
        for own in missing {
            TemplatePreview.load(own, height: height) {
                keep($0, own)
                done()
            }
        }
    }

    static func drawPile(in bounds: CGRect) {
        for (key, shift, turn) in pile {
            let size = shift == 0 ? CGSize(width: 57, height: 80) : CGSize(width: 53, height: 74)
            NSGraphicsContext.saveGraphicsState()
            defer { NSGraphicsContext.restoreGraphicsState() }
            let place = NSAffineTransform()
            place.translateX(by: bounds.midX + shift, yBy: 54)
            place.rotate(byDegrees: turn)
            place.concat()
            let page = CGRect(x: -size.width / 2, y: -size.height / 2, width: size.width, height: size.height)
            NSColor.white.setFill()
            page.fill()
            if let own = known[key] { own.draw(in: page, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: [.interpolation: NSImageInterpolation.high.rawValue]) } else {
                Palette.fieldBorder.setStroke()
                NSBezierPath(rect: page.insetBy(dx: 0.5, dy: 0.5)).stroke()
            }
        }
    }
}

/// 오른쪽: 책상에 옆으로 늘어놓은 쪽들과, 그 아래의 쪽 단추와 시작 단추. 종이 위에는 아무것도 얹지 않는다.
@MainActor
private final class PaperDesk: Surface {
    /// 종이 아래에 단추가 놓이는 자리. 종이의 위, 종이와 단추 사이, 단추의 아래가 모두 `Space.huge`다.
    private static let bar = Space.huge - PaperRow.bottom + Height.control + Space.huge
    private let papers = PaperRow()
    private let scroll = PaperScroll()
    private let place = Label("", Typeface.digits, Palette.secondaryText)
    private let begin: PushButton
    private lazy var back = ToolButton("앞 쪽", icon: .symbol("chevron.left")) { [weak self] _ in self?.turn(-1) }
    private lazy var next = ToolButton("다음 쪽", icon: .symbol("chevron.right")) { [weak self] _ in self?.turn(1) }
    private lazy var pager = row([back, place, next], spacing: Space.tiny)
    private var name = ""

    init(onBegin: @escaping @MainActor () -> Void) {
        begin = PushButton("이 템플릿으로 시작", isPrimary: true, key: "\r", act: onBegin)
        super.init(Palette.desk)
        // 막대는 두지 않는다. 몇째 쪽인지는 아래에 적혀 있고, 막대의 자리만큼 종이가 작아진다.
        (scroll.documentView, scroll.drawsBackground) = (papers, false)
        (scroll.automaticallyAdjustsContentInsets, scroll.verticalScrollElasticity) = (false, .none)
        scroll.onWheel = { [weak self] in self?.turn($0) }
        for button in [back, next] { button.takesFocus = true }
        for view in [scroll, pager, begin] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: topAnchor), scroll.leadingAnchor.constraint(equalTo: leadingAnchor), scroll.trailingAnchor.constraint(equalTo: trailingAnchor), scroll.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Self.bar),
            begin.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Space.huge), begin.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Space.huge),
            pager.centerXAnchor.constraint(equalTo: centerXAnchor), pager.centerYAnchor.constraint(equalTo: begin.centerYAnchor),
        ])
        NotificationCenter.default.addObserver(self, selector: #selector(settle), name: NSScrollView.didEndLiveScrollNotification, object: scroll)
        NotificationCenter.default.addObserver(self, selector: #selector(moved), name: NSView.boundsDidChangeNotification, object: scroll.contentView)
        update()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    /// 여는 동안에는 빈 종이다.
    func show(_ session: EngineSession?, _ template: Template?) {
        name = template?.name ?? ""
        papers.session = session
        papers.setAccessibilityHelp(template?.parts)
        layoutSubtreeIfNeeded()
        papers.fit(scroll.contentSize)
        jump(to: 0)
        update()
    }

    override func layout() {
        super.layout()
        papers.fit(scroll.contentSize)
    }

    private var current: Int { min(max(0, Int((scroll.contentView.bounds.minX / papers.step).rounded())), papers.count - 1) }

    /// 옆 쪽으로 넘긴다. 잇달아 누르면 넘기던 중이어도 그다음 쪽으로 간다.
    func turn(_ step: Int) {
        let target = min(max(0, (heading ?? current) + step), papers.count - 1)
        guard target != heading ?? current else { return }
        go(to: target)
        Announcer.say("\(target + 1)쪽", from: self)
    }

    /// 넘어가고 있는 쪽
    private var heading: Int?

    private func go(to page: Int) {
        guard window?.isVisible == true, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return jump(to: page) }
        heading = page
        update()
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.22
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            scroll.contentView.animator().setBoundsOrigin(NSPoint(x: CGFloat(page) * papers.step, y: 0))
        }
        // 넘기는 도중에 다른 쪽으로 갔으면 그 넘김이 마무리한다.
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(arrive), object: nil)
        perform(#selector(arrive), with: nil, afterDelay: 0.24, inModes: [.common])
    }

    @objc private func arrive() { if let heading { jump(to: heading) } }

    private func jump(to page: Int) {
        heading = nil
        scroll.contentView.scroll(to: NSPoint(x: CGFloat(page) * papers.step, y: 0))
        scroll.reflectScrolledClipView(scroll.contentView)
        update()
    }

    /// 손을 떼면 가까운 쪽이 가운데에 온다.
    @objc private func settle() { go(to: current) }

    @objc private func moved() { if heading == nil { update() } }

    private func update() {
        let (page, count) = (heading ?? current, papers.count)
        pager.isHidden = count < 2
        place.stringValue = "\(page + 1) / \(count)쪽"
        (back.isEnabled, next.isEnabled) = (page > 0, page < count - 1)
        papers.setAccessibilityLabel(papers.session == nil ? "여는 중" : "\(name) 미리 보기, 모두 \(count)쪽 가운데 \(page + 1)쪽")
    }
}

/// 세로로만 도는 마우스 바퀴로도 쪽을 넘긴다.
private final class PaperScroll: NSScrollView {
    var onWheel: (Int) -> Void = { _ in }
    override func scrollWheel(with event: NSEvent) {
        if !event.hasPreciseScrollingDeltas, abs(event.scrollingDeltaY) > abs(event.scrollingDeltaX) { onWheel(event.scrollingDeltaY < 0 ? 1 : -1) } else { super.scrollWheel(with: event) }
    }
}

/// 옆으로 늘어놓은 쪽들. 문서 창에서 보게 될 그대로 그린다. 한 쪽이 다 보이고, 다음 쪽의 가장자리가 옆에 걸린다.
@MainActor
private final class PaperRow: NSView {
    /// `bottom`은 종이의 그림자가 잘리지 않을 만큼이다.
    static let (top, bottom, gap): (CGFloat, CGFloat, CGFloat) = (Space.huge, 8, Space.large)
    var session: EngineSession? { didSet { sizes = session.map { own in (0..<own.pageCount).map(own.pageSize) } ?? [CGSize(width: 210, height: 297)] } }
    private var sizes = [CGSize(width: 210, height: 297)]
    private var room = CGSize.zero

    override var isFlipped: Bool { true }

    init() {
        super.init(frame: .zero)
        setAccessibilityElement(true)
        setAccessibilityRole(.image)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    var count: Int { sizes.count }
    /// 쪽 하나를 넘길 때 옮기는 거리. 쪽의 크기가 섞여 있어도 같다.
    var step: CGFloat { paper.width + Self.gap }

    /// 첫 쪽이 놓이는 크기. 다른 쪽은 이 자리의 가운데에 맞춰 넣는다.
    private var paper: CGSize {
        let (first, height) = (sizes[0], max(1, room.height - Self.top - Self.bottom))
        let scale = min(height / first.height, max(1, room.width - 64) / first.width)
        return CGSize(width: (first.width * scale).rounded(), height: (first.height * scale).rounded())
    }

    /// 보이는 자리에 맞춘다. 첫 쪽과 끝 쪽도 가운데에 온다.
    func fit(_ room: CGSize) {
        self.room = room
        setFrameSize(CGSize(width: room.width + CGFloat(count - 1) * step, height: room.height))
        needsDisplay = true
    }

    private func place(_ index: Int) -> CGRect {
        let (slot, size) = (paper, sizes[index])
        let scale = min(slot.width / size.width, slot.height / size.height)
        let own = CGSize(width: size.width * scale, height: size.height * scale)
        let middle = room.width / 2 + CGFloat(index) * step
        return CGRect(x: middle - own.width / 2, y: Self.top + (slot.height - own.height) / 2, width: own.width, height: own.height)
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        for index in sizes.indices {
            let page = place(index)
            guard page.insetBy(dx: -16, dy: -16).intersects(dirtyRect) else { continue }
            context.saveGState()
            context.setShadow(offset: CGSize(width: 0, height: -2), blur: 10, color: CGColor(gray: 0, alpha: 0.2))
            context.setFillColor(gray: 1, alpha: 1)
            context.fill(page)
            context.restoreGState()
            guard let session else { continue }
            context.saveGState()
            context.clip(to: page)
            context.translateBy(x: page.minX, y: page.minY)
            let scale = page.width / sizes[index].width
            context.scaleBy(x: scale, y: scale)
            session.draw(page: index, in: context)
            context.restoreGState()
        }
    }
}
