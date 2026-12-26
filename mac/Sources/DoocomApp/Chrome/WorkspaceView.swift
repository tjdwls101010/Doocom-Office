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
        // 두컴 AI는 사람이 부른 것이라 접지 않는다. 사이드바를 먼저 접고, 그래도 본문이 좁으면 본문 위에 겹친다.
        if options.assist {
            let room = { (sidebar: Bool) in width - (sidebar ? SidebarView.width + 1 : 0) - AssistPanel.width - 1 }
            // 방금 ⌘F나 단추로 연 사이드바는 접지 않는다. 접으면 눌러도 아무 일이 없다.
            if room(sidebar) < pageRoom, options.favored != .sidebar { sidebar = false }
            return Panels(sidebar: sidebar, inspector: false, assist: true, floats: room(sidebar) < pageRoom)
        }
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
    /// 두컴 AI를 켠 뒤에만 있다.
    private(set) var assist: AssistPanel?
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
    /// 본문과 그 위의 눈금자와 경고. 판이 드나드는 동안 판의 끝까지만 보인다.
    private let stage = Stage()
    private let ribbonBack = Surface(Palette.frame)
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
        // 제목 막대를 피해 스스로 밀지 않게 한다. 자리는 여기서 모두 정한다.
        for own in [scroll, gridScroll] { own.automaticallyAdjustsContentInsets = false }
        ribbonBack.addSubview(ribbon)
        Backdrop(solid: Palette.chrome).lay(under: self)
        for view in [stage, ribbonBack, sidebar, inspector, status] as [NSView] + lines {
            view.translatesAutoresizingMaskIntoConstraints = true
            addSubview(view)
        }
        for view in [scroll, gridScroll, ruler, banner] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = true
            stage.addSubview(view)
        }
        banner.onResize = { [weak self] in self?.needsLayout = true }
        status.onZoom = { [weak self] in self?.setZoom($0) }
        registerForDraggedTypes([.fileURL])
        update(host.state)
    }

    /// 두컴 AI를 켜거나 껐다.
    func setAssist(_ own: AssistPanel?) {
        guard own !== assist else { return }
        if let assist, FocusOrder.holds(assist, in: window) { window?.makeFirstResponder(main) }
        assist?.removeFromSuperview()
        assist = own
        if let own {
            own.translatesAutoresizingMaskIntoConstraints = true
            addSubview(own, positioned: .above, relativeTo: inspector)
            own.isHidden = true
        }
        needsLayout = true
    }

    /// 오른쪽에 보이는(또는 드나드는) 판과 그 폭
    private var rightKind = Panels.Right.inspector
    private var right: NSView { rightKind == .assist ? assist ?? inspector : inspector }
    private var rightWidth: CGFloat { rightKind == .assist ? AssistPanel.width : InspectorView.width }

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
            isAsked = (state.view.sidebar, state.view.inspector, state.view.assist) != (options.sidebar, options.inspector, options.assist) && state.view.layout == options.layout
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
        let shown = PanelRule.visible(options, width: bounds.width)
        if shown != panels {
            // 초점이 있던 판이 숨으면 창이 초점을 가져가거나 보이지 않는 칸으로 넘긴다. 숨기기 전에, 움직이기 시작할 때 본문으로 돌린다. 끝날 때 돌리면 그사이에 친 글이 사라지는 칸으로 간다.
            if ([(sidebar as NSView, shown.sidebar), (inspector, shown.inspector)] + (assist.map { [($0 as NSView, shown.assist)] } ?? [])).contains(where: { !$1 && FocusOrder.holds($0, in: window) }) { window?.makeFirstResponder(main) }
            let before = panels
            panels = shown
            // 속성과 두컴 AI는 같은 자리를 나눠 써서, 둘 사이를 오갈 때는 드나드는 것이 없다. 바로 바꿔 놓는다.
            let swaps = before.right != nil && shown.right != nil && before.right != shown.right || before.floats != shown.floats && before.right == shown.right
            rightKind = shown.right ?? before.right ?? rightKind
            // 처음 놓을 때, 창이 좁아져 저절로 접힐 때, 줄을 바꿔 놓는 '모든 쪽 보기'에서는 바로 바뀐다.
            if isAsked, !swaps, !options.allPages, slide.map({ $0.size == bounds.size }) ?? (laidOut == bounds.size), Self.canMove(self) { return begin(from: before) }
            stop()
        } else if let slide, slide.size != bounds.size || options.allPages {
            stop()
        }
        isAsked = false
        laidOut = bounds.size
        place()
        if slide == nil { settle() }
    }

    /// 지금 보이는(또는 보이러 가는) 판들
    private(set) var panels = Panels()
    /// 사람이 방금 판을 켜거나 껐다.
    private var isAsked = false
    private var laidOut: CGSize?

    /// 모든 것의 자리를 잡는다. 판이 움직이는 동안 본문은 넓은 쪽의 자리에 놓이고, 판이 그 위를 지나간다.
    private func place() {
        ribbon.isOpen = options.ribbonOpen
        let hasRibbon = options.layout == .ribbon
        stage.frame = bounds
        // 내용은 제목 막대의 아래까지 깔린다. 탭 막대가 있으면 그만큼 더 내려온다.
        let bar = safeAreaInsets.top
        let top = bar + (hasRibbon ? ribbon.intrinsicContentSize.height : 0)
        ribbonBack.isHidden = !hasRibbon
        ribbonBack.frame = CGRect(x: 0, y: bar, width: bounds.width, height: top - bar)
        ribbon.frame = ribbonBack.bounds
        let bottom = bounds.height - StatusBarView.height
        status.frame = CGRect(x: 0, y: bottom, width: bounds.width, height: StatusBarView.height)
        lines[0].frame = CGRect(x: 0, y: top, width: bounds.width, height: 1)
        let body = CGRect(x: 0, y: top + 1, width: bounds.width, height: max(0, bottom - top - 1))
        let drawn = slide.map { Panels(sidebar: panels.sidebar || $0.before.sidebar, inspector: panels.right != nil || $0.before.right != nil) } ?? panels
        (sidebar.isHidden, lines[1].isHidden) = (!drawn.sidebar, !drawn.sidebar)
        let hasRight = slide == nil ? panels.right != nil : drawn.inspector
        (inspector.isHidden, lines[2].isHidden) = (!hasRight || rightKind != .inspector, !hasRight)
        assist?.isHidden = !hasRight || rightKind != .assist
        assist?.isFloating = panels.floats
        page.spare = panels.floats ? AssistPanel.width : 0
        // 움직이는 판의 자리는 본문이 차지한다. 비워 두면 판이 오기 전까지 종이도 바탕도 없는 띠가 보인다.
        let kept = slide.map { Panels(sidebar: panels.sidebar && !$0.moving.sidebar, inspector: panels.right != nil && !$0.moving.inspector) } ?? Panels(sidebar: panels.sidebar, inspector: panels.right != nil)
        let left = kept.sidebar ? SidebarView.width + 1 : 0
        // 겹친 판은 본문의 폭을 빼앗지 않는다.
        let right = bounds.width - (kept.inspector && !panels.floats ? rightWidth + 1 : 0)
        sidebar.frame = CGRect(x: 0, y: body.minY, width: SidebarView.width, height: body.height)
        lines[1].frame = CGRect(x: SidebarView.width, y: body.minY, width: 1, height: body.height)
        lines[2].frame = CGRect(x: bounds.width - rightWidth - 1, y: body.minY, width: 1, height: body.height)
        self.right.frame = CGRect(x: bounds.width - rightWidth, y: body.minY, width: rightWidth, height: body.height)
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
        palette?.frame = paletteFrame
        followScroll()
    }

    /// 자리가 정해진 뒤에 한 번 하는 일
    private func settle() {
        page.refit()
        followScroll()
    }

    // MARK: 판의 움직임

    /// 판을 켜고 끄는 동안. 무엇이 어디로 갔는지 보이고 읽던 줄을 놓치지 않게, 판은 창의 자기 쪽 끝에서 미끄러지고 종이는 새 가운데로 옮겨 간다.
    ///
    /// 옮기는 것은 이미 그린 그림이다. 쪽을 다시 놓지 않으므로 긴 문서에서도 끊기지 않고, 그동안에도 글을 칠 수 있다.
    private struct Slide {
        let before: Panels
        /// 드나들고 있는 판
        let moving: Panels
        let size: CGSize
        /// 끝났을 때 본문이 가로로 굴러 있을 곳
        let scrolled: CGPoint
        let id: Int
    }

    private var slide: Slide?
    var isSliding: Bool { slide != nil }
    private static let duration: CGFloat = 0.2
    private static let key = "slide"

    /// 시스템의 '동작 줄이기'가 켜져 있거나 창이 화면에 없으면 움직이지 않는다. 시험은 이것을 바꾼다.
    static var canMove: (WorkspaceView) -> Bool = { $0.window?.isVisible == true && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    /// 옮겨지는 것들과 저마다 있는 곳. 옮기는 동안에 물으면 화면에 보이는 곳이다.
    private func offset(_ view: NSView) -> CGFloat {
        if let shown = view.layer?.presentation()?.value(forKeyPath: "transform.translation.x") as? CGFloat { return shown }
        // 아직 한 장면도 그리지 않았으면 떠나는 곳에 있다.
        return (view.layer?.animation(forKey: Self.key) as? CABasicAnimation)?.fromValue as? CGFloat ?? 0
    }

    /// 종이의 가운데가 이 화면의 어디에 있는가
    private var paper: CGFloat {
        let at = page.session.caret.page
        guard page.pageFrames.indices.contains(at) else { return bounds.midX }
        return convert(CGPoint(x: page.pageFrames[at].midX, y: 0), from: page).x
    }

    private func begin(from before: Panels) {
        isAsked = false
        let moving = slide != nil
        let from = (paper: paper + (moving ? offset(page) : 0), sidebar: moving ? offset(sidebar) : before.sidebar ? 0 : -SidebarView.width - 1, inspector: moving ? offset(right) : before.right != nil ? 0 : rightWidth + 1)
        // 되돌아가는 길이면 앞서 떠난 판도 함께 있어야 한다.
        let old = Panels(sidebar: before.sidebar || slide?.before.sidebar == true, inspector: before.right != nil || slide?.before.inspector == true)
        let hidden = (sidebar: -SidebarView.width - 1, inspector: rightWidth + 1)
        let still = Panels(sidebar: from.sidebar == (panels.sidebar ? 0 : hidden.sidebar), inspector: from.inspector == (panels.right != nil ? 0 : hidden.inspector))
        // 다 옮긴 뒤의 자리를 먼저 놓아 보고, 거기까지 갈 거리를 잰다.
        slide = nil
        place()
        let (target, scrolled) = (paper, scroll.contentView.bounds.origin)
        let id = (lastSlide &+ 1)
        lastSlide = id
        slide = Slide(before: old, moving: Panels(sidebar: !still.sidebar, inspector: !still.inspector), size: bounds.size, scrolled: scrolled, id: id)
        place()
        let now = paper
        let moves: [(NSView, CGFloat, CGFloat)] = [
            (page, from.paper - now, target - now), (ruler, from.paper - now, target - now), (sidebar, from.sidebar, panels.sidebar ? 0 : -SidebarView.width - 1), (lines[1], from.sidebar, panels.sidebar ? 0 : -SidebarView.width - 1),
            (right, from.inspector, panels.right != nil ? 0 : rightWidth + 1), (lines[2], from.inspector, panels.right != nil ? 0 : rightWidth + 1),
        ]
        // 도중에 되돌리면 온 만큼만 걸린다.
        let way = max(abs(moves[2].2 - moves[2].1) / SidebarView.width, abs(moves[4].2 - moves[4].1) / rightWidth)
        let time = Self.duration * min(max(way, 0.2), 1)
        for (view, from, to) in moves {
            let move = CABasicAnimation(keyPath: "transform.translation.x")
            (move.fromValue, move.toValue, move.duration) = (from, to, time)
            move.timingFunction = CAMediaTimingFunction(name: .easeOut)
            // 다 간 뒤에 마지막 자리를 놓을 때까지 거기에 머문다.
            (move.fillMode, move.isRemovedOnCompletion) = (.forwards, false)
            view.layer?.add(move, forKey: Self.key)
        }
        cut(from: from.sidebar, from.inspector, time)
        // 애니메이션이 끝났다는 알림은 창이 가려져 있으면 오지 않는다. 시계로 끝낸다. 움직임은 이 장면을 다 그린 뒤에 시작하므로 조금 넉넉히 기다린다. 그동안 마지막 자리에 머물러 있어 보이는 차이는 없다.
        let end = Timer(timeInterval: time + 0.05, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.finish(id) } }
        RunLoop.main.add(end, forMode: .common)
        laidOut = bounds.size
    }

    private var lastSlide = 0

    /// 옮기던 것을 그만두고 바로 마지막 자리로 간다.
    private func stop() {
        guard slide != nil else { return }
        slide = nil
        still()
    }

    /// 다 옮겼으면 마지막 자리를 한 번 놓는다. 그림을 옮겨 둔 것과 새로 놓은 것이 같은 자리라 바뀌는 것이 보이지 않는다.
    private func finish(_ id: Int) {
        guard let slide, slide.id == id else { return }
        self.slide = nil
        place()
        scroll.contentView.scroll(to: CGPoint(x: slide.scrolled.x, y: scroll.contentView.bounds.minY))
        scroll.reflectScrolledClipView(scroll.contentView)
        settle()
        still()
    }

    /// 본문이 보이는 폭을 판의 끝과 함께 옮긴다. 판의 뒤로 본문이 비치지 않는다.
    private func cut(from sidebarOffset: CGFloat, _ inspectorOffset: CGFloat, _ time: CGFloat) {
        let edges = { (sidebar: CGFloat, inspector: CGFloat) in (SidebarView.width + 1 + sidebar, self.bounds.width - self.rightWidth - 1 + inspector) }
        let old = edges(sidebarOffset, inspectorOffset)
        let new = edges(panels.sidebar ? 0 : -SidebarView.width - 1, panels.right != nil ? 0 : rightWidth + 1)
        let mask = CALayer()
        mask.backgroundColor = .black
        mask.frame = CGRect(x: new.0, y: 0, width: new.1 - new.0, height: bounds.height)
        for (path, from, to) in [("position.x", (old.0 + old.1) / 2, (new.0 + new.1) / 2), ("bounds.size.width", old.1 - old.0, new.1 - new.0)] {
            let move = CABasicAnimation(keyPath: path)
            (move.fromValue, move.toValue, move.duration) = (from, to, time)
            move.timingFunction = CAMediaTimingFunction(name: .easeOut)
            (move.fillMode, move.isRemovedOnCompletion) = (.forwards, false)
            mask.add(move, forKey: path)
        }
        stage.layer?.mask = mask
    }

    private func still() {
        stage.layer?.mask = nil
        for view in [page, ruler, sidebar, inspector, lines[1], lines[2]] as [NSView] + [assist].compactMap({ $0 }) {
            view.layer?.removeAnimation(forKey: Self.key)
        }
    }

    // MARK: 초점

    /// 본문 → 사이드바 → 속성 패널을 돈다. 닫힌 판은 건너뛴다. 갈 데가 없으면 거짓이다.
    func moveFocus(_ way: Int) -> Bool {
        let panes = [main] + (panels.sidebar ? [sidebar] : []) + (panels.inspector ? [inspector] : []) + (panels.assist ? [assist].compactMap { $0 } : [])
        guard panes.count > 1 else { return false }
        let here = panes.firstIndex { FocusOrder.holds($0, in: window) } ?? 0
        switch panes[(here + way + panes.count) % panes.count] {
        case sidebar: sidebar.takeFocus()
        case inspector: inspector.takeFocus()
        case let own as AssistPanel: own.takeFocus()
        default: window?.makeFirstResponder(main)
        }
        return true
    }

    // MARK: ⌘K

/// 낮거나 좁은 창에서는 그만큼 줄인다. 넘치면 아래의 결과가 창 밖으로 잘린다.
    private var paletteFrame: CGRect {
        let (bar, height) = (safeAreaInsets.top, bounds.height - safeAreaInsets.top)
        let size = PaletteView.size(in: CGSize(width: bounds.width - 16, height: height - 16))
        return CGRect(origin: NSPoint(x: ((bounds.width - size.width) / 2).rounded(), y: bar + min(64, max(8, height - size.height - 8))), size: size)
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

/// 본문이 놓이는 바닥. 빈 곳은 누르지 못한다.
private final class Stage: NSView {
    override var isFlipped: Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        return hit === self ? nil : hit
    }
}
