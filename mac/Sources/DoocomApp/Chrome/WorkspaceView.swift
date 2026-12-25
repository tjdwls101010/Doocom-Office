import AppKit
import DesignSystem
import DoocomKit

/// 창이 좁을 때 옆의 판을 접는 규칙. 본문이 이 폭보다 좁아지면 덜 중요한 판부터 숨긴다.
@MainActor
enum PanelRule {
    static let pageRoom: CGFloat = 520
    /// 사람이 방금 연 판은 본문이 이만큼만 남아도 둔다. 숨기면 단추와 ⌘F를 눌러도 아무 일이 없다. 가장 좁은 창(640)에서도 하나는 열린다.
    static let leastRoom: CGFloat = 370

    /// 간결 구성에서는 속성 패널이 서식의 전부라 사이드바를 먼저 접는다. 리본에서는 거꾸로다.
    static func visible(_ options: ViewOptions, width: CGFloat) -> Panels {
        var (sidebar, inspector) = (options.sidebar, options.inspector)
        let keepsInspector = options.favored.map { $0 == .inspector } ?? (options.layout == .compact)
        func room() -> CGFloat { width - (sidebar ? SidebarView.width + 1 : 0) - (inspector ? InspectorView.width + 1 : 0) }
        if room() < pageRoom, sidebar, inspector { if keepsInspector { sidebar = false } else { inspector = false } }
        if room() < (options.favored == .sidebar ? leastRoom : pageRoom) { sidebar = false }
        if room() < (options.favored == .inspector ? leastRoom : pageRoom) { inspector = false }
        return Panels(sidebar: sidebar, inspector: inspector)
    }
}

/// 문서 창의 내용: 리본, 사이드바, 눈금자와 본문, 속성 패널, 상태줄
@MainActor
final class WorkspaceView: NSView {
    let ribbon: RibbonView
    let sidebar: SidebarView
    let inspector: InspectorView
    let status: StatusBarView
    let ruler = RulerView()
    let banner = Banner()
    let scroll = NSScrollView()
    /// 모든 쪽 보기. 본문의 자리에 놓이고, 본문은 보던 자리 그대로 뒤에 남는다.
    let grid: PageGrid
    let gridScroll = NSScrollView()
    private let pictures: PagePictures
    private let page: PageView
    private var options = ViewOptions()
    private var lastState: DocumentState?
    private var palette: PaletteView?
    private let ribbonBack = Surface(Palette.chrome)
    private let lines = (0..<3).map { _ in Hairline() }

    init(page: PageView, host: CommandHost, source: SidebarSource, gridZoom: CGFloat) {
        self.page = page
        pictures = PagePictures(source: source)
        grid = PageGrid(source: source, pictures: pictures, zoom: gridZoom)
        ribbon = RibbonView(host: host)
        sidebar = SidebarView(source: source, pictures: pictures)
        inspector = InspectorView(host: host)
        status = StatusBarView(host: host)
        super.init(frame: CGRect(x: 0, y: 0, width: 1240, height: 820))
        scroll.documentView = page
        (scroll.hasVerticalScroller, scroll.hasHorizontalScroller, scroll.autohidesScrollers) = (true, true, true)
        scroll.backgroundColor = Palette.desk
        gridScroll.documentView = grid
        (gridScroll.hasVerticalScroller, gridScroll.autohidesScrollers, gridScroll.backgroundColor, gridScroll.isHidden) = (true, true, Palette.desk, true)
        ribbonBack.addSubview(ribbon)
        for view in [ribbonBack, sidebar, scroll, gridScroll, ruler, banner, inspector, status] as [NSView] + lines {
            view.translatesAutoresizingMaskIntoConstraints = true
            addSubview(view)
        }
        banner.onResize = { [weak self] in self?.needsLayout = true }
        status.onZoom = { [weak self] in self?.setZoom($0) }
        registerForDraggedTypes([.fileURL])
        update(host.state)
    }

    // MARK: 문서를 놓아 열기. 본문에 놓은 것은 본문이 받는다.

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { DocumentDrop.files(sender.draggingPasteboard).isEmpty ? [] : .copy }
    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool { DocumentDrop.take(DocumentDrop.files(sender.draggingPasteboard)) }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    override var isFlipped: Bool { true }

    func update(_ state: DocumentState) {
        guard state != lastState else { return }
        let contextChanged = lastState?.context != state.context
        lastState = state
        ribbon.update(state)
        inspector.update(state)
        if contextChanged { inspector.contextChanged() }
        sidebar.update(state)
        status.update(state)
        ruler.update(state)
        if state.view != options {
            options = state.view
            needsLayout = true
        }
    }

    // MARK: 지금 화면

    /// 초점과 글쇠를 받을 화면
    var main: NSView { options.allPages ? grid : page }

    /// 상태줄의 막대와 확대 명령은 보이는 화면의 것이다.
    func setZoom(_ value: CGFloat) { options.allPages ? grid.setZoom(value) : page.setZoom(value) }
    func zoomStep(_ way: CGFloat) { options.allPages ? grid.zoomStep(way) : page.zoomStep(way) }

    /// 문서의 내용이 바뀌었다. 그려 둔 쪽은 모두 낡았다.
    func contentChanged() {
        pictures.forget()
        if options.allPages { grid.reload() }
    }

    /// 눈금자가 본문의 스크롤과 확대를 따라가게 한다.
    func followScroll() {
        let index = page.session.caret.page
        guard page.pageFrames.indices.contains(index) else { return }
        ruler.follow(pageLeft: page.pageFrames[index].minX - scroll.contentView.bounds.minX, zoom: page.zoom)
    }

    override func layout() {
        super.layout()
        ribbon.isOpen = options.ribbonOpen
        let hasRibbon = options.layout == .ribbon
        let top = hasRibbon ? ribbon.intrinsicContentSize.height : 0
        ribbonBack.isHidden = !hasRibbon
        ribbonBack.frame = CGRect(x: 0, y: 0, width: bounds.width, height: top)
        ribbon.frame = ribbonBack.bounds
        let bottom = bounds.height - StatusBarView.height
        status.frame = CGRect(x: 0, y: bottom, width: bounds.width, height: StatusBarView.height)
        lines[0].frame = CGRect(x: 0, y: top, width: bounds.width, height: 1)
        let body = CGRect(x: 0, y: top + 1, width: bounds.width, height: max(0, bottom - top - 1))
        let shown = PanelRule.visible(options, width: bounds.width)
        // 초점이 있던 판이 숨으면 창이 초점을 가져가거나 보이지 않는 칸으로 넘긴다. 숨기기 전에 본문으로 돌린다.
        if [(sidebar as NSView, shown.sidebar), (inspector, shown.inspector)].contains(where: { !$1 && FocusOrder.holds($0, in: window) }) { window?.makeFirstResponder(main) }
        (sidebar.isHidden, lines[1].isHidden) = (!shown.sidebar, !shown.sidebar)
        (inspector.isHidden, lines[2].isHidden) = (!shown.inspector, !shown.inspector)
        let left = shown.sidebar ? SidebarView.width + 1 : 0
        let right = bounds.width - (shown.inspector ? InspectorView.width + 1 : 0)
        sidebar.frame = CGRect(x: 0, y: body.minY, width: SidebarView.width, height: body.height)
        lines[1].frame = CGRect(x: SidebarView.width, y: body.minY, width: 1, height: body.height)
        lines[2].frame = CGRect(x: right, y: body.minY, width: 1, height: body.height)
        inspector.frame = CGRect(x: right + 1, y: body.minY, width: InspectorView.width, height: body.height)
        let hasRuler = options.ruler && !options.allPages
        let rulerHeight = hasRuler ? RulerView.height : 0
        ruler.isHidden = !hasRuler
        (scroll.isHidden, gridScroll.isHidden) = (options.allPages, !options.allPages)
        if !options.allPages { pictures.visible = [] }
        let bannerHeight = banner.height(for: right - left)
        banner.isHidden = bannerHeight == 0
        banner.frame = CGRect(x: left, y: body.minY, width: right - left, height: bannerHeight)
        let pageTop = body.minY + bannerHeight
        ruler.frame = CGRect(x: left, y: pageTop, width: right - left, height: rulerHeight)
        scroll.frame = CGRect(x: left, y: pageTop + rulerHeight, width: right - left, height: max(0, body.maxY - pageTop - rulerHeight))
        if options.allPages {
            gridScroll.frame = scroll.frame
            grid.arrange()
        }
        page.setFrameSize(page.frame.size)
        page.refit()
        palette?.frame = paletteFrame
        followScroll()
    }

    // MARK: 초점

    /// 본문 → 사이드바 → 속성 패널을 돈다. 닫힌 판은 건너뛴다. 갈 데가 없으면 거짓이다.
    func moveFocus(_ way: Int) -> Bool {
        let panes = [main] + [sidebar, inspector].filter { !$0.isHidden }
        guard panes.count > 1 else { return false }
        let here = panes.firstIndex { FocusOrder.holds($0, in: window) } ?? 0
        switch panes[(here + way + panes.count) % panes.count] {
        case sidebar: sidebar.takeFocus()
        case inspector: inspector.takeFocus()
        default: window?.makeFirstResponder(main)
        }
        return true
    }

    // MARK: ⌘K

/// 낮거나 좁은 창에서는 그만큼 줄인다. 넘치면 아래의 결과가 창 밖으로 잘린다.
    private var paletteFrame: CGRect {
        let size = CGSize(width: min(PaletteView.size.width, bounds.width - 16), height: min(PaletteView.size.height, bounds.height - 16))
        return CGRect(origin: NSPoint(x: ((bounds.width - size.width) / 2).rounded(), y: min(64, max(8, bounds.height - size.height - 8))), size: size)
    }
    var isPaletteOpen: Bool { palette != nil }

    @discardableResult
    func openPalette(host: CommandHost) -> PaletteView {
        if let palette { return palette }
        let own = PaletteView(host: host) { [weak self] in self?.closePalette() }
        own.frame = paletteFrame
        addSubview(own)
        palette = own
        window?.makeFirstResponder(own.box.input)
        return own
    }

    func closePalette() {
        palette?.removeFromSuperview()
        palette = nil
        window?.makeFirstResponder(main)
    }

    /// 판 바깥을 누르면 닫는다.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        if let palette, let hit, !hit.isDescendant(of: palette), NSApplication.shared.currentEvent?.type == .leftMouseDown { DispatchQueue.main.async { [weak self] in self?.closePalette() } }
        return hit
    }
}
