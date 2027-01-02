import AppKit
import DesignSystem
import DoocomKit

/// 창이 좁을 때 옆의 판을 접는 규칙. 본문이 이 폭보다 좁아지면 덜 중요한 판부터 숨긴다.
@MainActor
enum PanelRule {
    static let pageRoom: CGFloat = 520
    /// 사람이 방금 연 판은 본문이 이만큼만 남아도 둔다. 숨기면 단추와 ⌘F를 눌러도 아무 일이 없다. 가장 좁은 창(640)에서도 하나는 열린다.
    static let leastRoom: CGFloat = 370

    /// 열어 둔 속성과 두컴 AI를 나란히 놓아도 본문이 넉넉한가. 이것 때문에 사이드바를 접지는 않는다.
    static func holdsBoth(_ options: ViewOptions, width: CGFloat) -> Bool {
        options.assist && options.inspector && width - (options.sidebar ? SidebarView.width + 1 : 0) - InspectorView.width - 1 - AssistPanel.width - 1 >= pageRoom
    }

    /// 간결 구성에서는 속성 패널이 서식의 전부라 사이드바를 먼저 접는다. 리본에서는 거꾸로다.
    static func visible(_ options: ViewOptions, width: CGFloat) -> Panels {
        var (sidebar, inspector) = (options.sidebar, options.inspector)
        if holdsBoth(options, width: width) { return Panels(sidebar: sidebar, inspector: true, assist: true) }
        // 둘 가운데 하나만 들어가면 마지막에 연 쪽이 남고, 다른 쪽은 자리가 나면 돌아온다.
        if options.assist, !inspector || options.latest == .assist { return besideAssist(options, width: width) }
        let keepsInspector = options.favored.map { $0 == .inspector } ?? (options.layout == .compact)
        func room() -> CGFloat { width - (sidebar ? SidebarView.width + 1 : 0) - (inspector ? InspectorView.width + 1 : 0) }
        if room() < pageRoom, sidebar, inspector { if keepsInspector { sidebar = false } else { inspector = false } }
        if room() < (options.favored == .sidebar ? leastRoom : pageRoom) { sidebar = false }
        if room() < (options.favored == .inspector ? leastRoom : pageRoom) { inspector = false }
        // 속성도 들어가지 않으면 열어 둔 두컴 AI가 돌아온다.
        if options.assist, !inspector { return besideAssist(options, width: width) }
        return Panels(sidebar: sidebar, inspector: inspector)
    }

    /// 두컴 AI는 사람이 부른 것이라 접지 않는다. 사이드바를 먼저 접고, 그래도 본문이 좁으면 본문 위에 겹친다.
    private static func besideAssist(_ options: ViewOptions, width: CGFloat) -> Panels {
        let room = { (sidebar: Bool) in width - (sidebar ? SidebarView.width + 1 : 0) - AssistPanel.width - 1 }
        // 방금 ⌘F나 단추로 연 사이드바는 접지 않는다. 접으면 눌러도 아무 일이 없다.
        let sidebar = options.sidebar && (room(true) >= pageRoom || options.favored == .sidebar)
        return Panels(sidebar: sidebar, inspector: false, assist: true, floats: room(sidebar) < pageRoom)
    }
}

/// 문서 창의 내용: 탭 줄, 도구 줄과 리본, 사이드바, 눈금자와 본문, 속성 패널, 상태줄
@MainActor
final class WorkspaceView: NSView {
    let tabs = TabBarView()
    let tools: ToolRow
    let ribbon: RibbonView
    let sidebar: SidebarView
    let inspector: InspectorView
    /// 두컴 AI를 켠 뒤에만 있다.
    private(set) var assist: AssistPanel?
    let status: StatusBarView
    let ruler = RulerView()
    let banner = Banner()
    let compareBar = CompareBar()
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
    private lazy var ribbonBack = Bar([tools, ribbon])
    /// 리본의 아래, 그리고 판마다 본문 쪽의 선
    private let ribbonLine = Hairline()
    private let lines: [Panels.Part: Hairline] = [.sidebar: Hairline(), .inspector: Hairline(), .assist: Hairline()]

    init(page: PageView, host: CommandHost, source: SidebarSource, gridZoom: CGFloat) {
        self.page = page
        pictures = PagePictures(source: source)
        grid = PageGrid(source: source, pictures: pictures, zoom: gridZoom)
        ribbon = RibbonView(host: host)
        tools = ToolRow(host: host)
        sidebar = SidebarView(source: source, pictures: pictures, host: host)
        inspector = InspectorView(host: host)
        status = StatusBarView(host: host)
        super.init(frame: CGRect(x: 0, y: 0, width: 1240, height: 820))
        scroll.contentView = PageClip()
        scroll.verticalScroller = HeldScroller()
        scroll.documentView = page
        (scroll.hasVerticalScroller, scroll.hasHorizontalScroller, scroll.autohidesScrollers) = (true, true, true)
        scroll.backgroundColor = Palette.desk
        gridScroll.documentView = grid
        (gridScroll.hasVerticalScroller, gridScroll.autohidesScrollers, gridScroll.backgroundColor, gridScroll.isHidden) = (true, true, Palette.desk, true)
        // 제목 막대를 피해 스스로 밀지 않게 한다. 자리는 여기서 모두 정한다.
        for own in [scroll, gridScroll] { own.automaticallyAdjustsContentInsets = false }
        ribbonBack.addSubview(ribbon)
        ribbonBack.addSubview(tools)
        tools.tabsWidth = { [ribbon] in ribbon.tabsWidth($0) }
        Backdrop(solid: Palette.chrome).lay(under: self)
        for view in [stage, tabs, ribbonBack, sidebar, inspector, status, ribbonLine] as [NSView] + Panels.Part.allCases.compactMap({ lines[$0] }) {
            view.translatesAutoresizingMaskIntoConstraints = true
            addSubview(view)
        }
        for view in [scroll, gridScroll, ruler, banner, compareBar] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = true
            stage.addSubview(view)
        }
        banner.onResize = { [weak self] in self?.needsLayout = true }
        compareBar.onResize = { [weak self] in self?.needsLayout = true }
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

    // MARK: 옆의 판들

    private func view(_ part: Panels.Part) -> NSView? { switch part { case .sidebar: sidebar; case .inspector: inspector; case .assist: assist } }
    private func width(_ part: Panels.Part) -> CGFloat { switch part { case .sidebar: SidebarView.width; case .inspector: InspectorView.width; case .assist: AssistPanel.width } }

    /// `shown`이 보일 때 판의 왼쪽 끝. 보이지 않는 판은 선까지 다 나간 자리다. 속성은 본문 쪽에, 두컴 AI는 창의 끝에 있고, 속성은 두컴 AI의 밑으로 드나든다.
    private func left(_ part: Panels.Part, in shown: Panels) -> CGFloat {
        let out = shown[part] ? 0 : width(part) + 1
        return switch part {
        case .sidebar: -out
        case .inspector: bounds.width - (shown.assist ? AssistPanel.width + 1 : 0) - InspectorView.width + out
        case .assist: bounds.width - AssistPanel.width + out
        }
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
        tools.update(state)
        arrangeTools()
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
        defer { onLayout() }
        let shown = PanelRule.visible(options, width: bounds.width)
        if shown != panels {
            // 초점이 있던 판이 숨으면 창이 초점을 가져가거나 보이지 않는 칸으로 넘긴다. 숨기기 전에, 움직이기 시작할 때 본문으로 돌린다. 끝날 때 돌리면 그사이에 친 글이 사라지는 칸으로 간다.
            if ([(sidebar as NSView, shown.sidebar), (inspector, shown.inspector)] + (assist.map { [($0 as NSView, shown.assist)] } ?? [])).contains(where: { !$1 && FocusOrder.holds($0, in: window) }) { window?.makeFirstResponder(main) }
            let before = panels
            panels = shown
            // 오른쪽에서 하나가 다른 하나의 자리에 들어서면 드나드는 것이 없다. 바로 바꿔 놓는다.
            let swaps = !before.right.isSubset(of: shown.right) && !shown.right.isSubset(of: before.right) || before.floats != shown.floats && before.assist == shown.assist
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

    /// 탭이 늘고 줄면(표, 그림·도형) 도구가 줄이는 만큼도 달라진다. 늘 함께 잡는다.
    private func arrangeTools() {
        tools.layout()
        ribbon.tabPlace = tools.tabs
    }

    /// 모든 것의 자리를 잡는다. 판이 움직이는 동안 본문은 넓은 쪽의 자리에 놓이고, 판이 그 위를 지나간다.
    private func place() {
        ribbon.isOpen = options.ribbonOpen
        let hasRibbon = options.layout == .ribbon
        stage.frame = bounds
        // 내용은 제목 막대의 아래까지 깔리고, 거기에 탭 줄이 놓인다. 전체 화면에서는 제목 막대가 없어 `safeAreaInsets`가 0이지만 탭 줄은 그대로라, 높이는 우리가 정한 것이다.
        let bar = TabBarView.height
        tabs.frame = CGRect(x: 0, y: 0, width: bounds.width, height: bar)
        let top = bar + (hasRibbon ? ribbon.intrinsicContentSize.height : ToolRow.height)
        ribbonBack.frame = CGRect(x: 0, y: bar, width: bounds.width, height: top - bar)
        ribbon.isHidden = !hasRibbon
        ribbon.frame = ribbonBack.bounds
        tools.frame = CGRect(x: 0, y: 0, width: bounds.width, height: ToolRow.height)
        arrangeTools()
        let bottom = bounds.height - StatusBarView.height
        status.frame = CGRect(x: 0, y: bottom, width: bounds.width, height: StatusBarView.height)
        ribbonLine.frame = CGRect(x: 0, y: top, width: bounds.width, height: 1)
        let body = CGRect(x: 0, y: top + 1, width: bounds.width, height: max(0, bottom - top - 1))
        assist?.isFloating = panels.floats
        page.spare = panels.floats ? AssistPanel.width : 0
        var (left, right) = (CGFloat(0), bounds.width)
        for part in Panels.Part.allCases {
            let isDrawn = panels[part] || slide?.before[part] == true
            view(part)?.isHidden = !isDrawn
            lines[part]?.isHidden = !isDrawn
            // 나가는 판도 제자리에 놓고 거기서 옮긴다.
            var here = panels
            here[part] = true
            let (x, width) = (self.left(part, in: here), width(part))
            view(part)?.frame = CGRect(x: x, y: body.minY, width: width, height: body.height)
            lines[part]?.frame = CGRect(x: part == .sidebar ? width : x - 1, y: body.minY, width: 1, height: body.height)
            // 움직이는 판의 자리는 본문이 차지한다. 비워 두면 판이 오기 전까지 종이도 바탕도 없는 띠가 보인다. 겹친 판은 본문의 폭을 빼앗지 않는다.
            guard panels[part], slide?.moving[part] != true, !(part == .assist && panels.floats) else { continue }
            if part == .sidebar { left += width + 1 } else { right -= width + 1 }
        }
        let hasRuler = options.ruler && !options.allPages
        let rulerHeight = hasRuler ? RulerView.height : 0
        ruler.isHidden = !hasRuler
        (scroll.isHidden, gridScroll.isHidden) = (options.allPages, !options.allPages)
        if !options.allPages { pictures.visible = [] }
        let bannerHeight = banner.height(for: right - left)
        banner.isHidden = bannerHeight == 0
        banner.frame = CGRect(x: left, y: body.minY, width: right - left, height: bannerHeight)
        let barHeight = compareBar.isOn ? CompareBar.height : 0
        compareBar.isHidden = !compareBar.isOn
        compareBar.frame = CGRect(x: left, y: body.minY + bannerHeight, width: right - left, height: barHeight)
        let pageTop = body.minY + bannerHeight + barHeight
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
        guard let row = page.rowFrame(ofPage: at) else { return bounds.midX }
        return convert(CGPoint(x: row.midX, y: 0), from: page).x
    }

    private func begin(from before: Panels) {
        isAsked = false
        let wasMoving = slide != nil
        let fromPaper = paper + (wasMoving ? offset(page) : 0)
        // 되돌아가는 길이면 앞서 떠난 판도 함께 있어야 한다.
        var old = before
        for part in Panels.Part.allCases where slide?.before[part] == true { old[part] = true }
        let parts = Panels.Part.allCases.filter { old[$0] || panels[$0] }
        var (from, to, moving) = ([Panels.Part: CGFloat](), [Panels.Part: CGFloat](), Panels(sidebar: false))
        for part in parts {
            if let view = view(part), wasMoving, !view.isHidden { from[part] = view.frame.minX + offset(view) } else { from[part] = left(part, in: before) }
            to[part] = left(part, in: panels)
            moving[part] = from[part] != to[part]
        }
        // 다 옮긴 뒤의 자리를 먼저 놓아 보고, 거기까지 갈 거리를 잰다.
        slide = nil
        place()
        let (target, scrolled) = (paper, scroll.contentView.bounds.origin)
        let id = (lastSlide &+ 1)
        lastSlide = id
        slide = Slide(before: old, moving: moving, size: bounds.size, scrolled: scrolled, id: id)
        place()
        let now = paper
        var moves: [(NSView, CGFloat, CGFloat)] = [(page, fromPaper - now, target - now), (ruler, fromPaper - now, target - now)]
        for part in parts {
            guard let view = view(part), let line = lines[part], let from = from[part], let to = to[part] else { continue }
            for own in [view, line] { moves.append((own, from - view.frame.minX, to - view.frame.minX)) }
        }
        // 도중에 되돌리면 온 만큼만 걸린다.
        let way = parts.map { abs((to[$0] ?? 0) - (from[$0] ?? 0)) / width($0) }.max() ?? 0
        let time = Self.duration * min(max(way, 0.2), 1)
        for (view, from, to) in moves { view.layer.map { Self.move($0, "transform.translation.x", from, to, time, key: Self.key) } }
        cut(from: from, to: to, time)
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

    /// 다 간 뒤에 마지막 자리를 놓을 때까지 거기에 머문다.
    private static func move(_ layer: CALayer, _ path: String, _ from: CGFloat, _ to: CGFloat, _ time: CGFloat, key: String) {
        let move = CABasicAnimation(keyPath: path)
        (move.fromValue, move.toValue, move.duration) = (from, to, time)
        move.timingFunction = CAMediaTimingFunction(name: .easeOut)
        (move.fillMode, move.isRemovedOnCompletion) = (.forwards, false)
        layer.add(move, forKey: key)
    }

    /// 보이는 폭을 판의 끝과 함께 옮긴다. 판의 뒤로 본문이 비치지 않고, 두컴 AI의 밑을 지나는 속성도 비치지 않는다.
    private func cut(from: [Panels.Part: CGFloat], to: [Panels.Part: CGFloat], _ time: CGFloat) {
        let edges = { (own: [Panels.Part: CGFloat]) in
            (own[.sidebar].map { $0 + SidebarView.width + 1 } ?? 0, [own[.inspector], own[.assist]].compactMap { $0 }.min().map { $0 - 1 } ?? self.bounds.width)
        }
        mask(stage, edges(from), edges(to), time)
        let inside = { (own: [Panels.Part: CGFloat]) in own[.inspector].flatMap { x in own[.assist].map { (CGFloat(0), min(InspectorView.width, max(0, $0 - 1 - x))) } } }
        if let old = inside(from), let new = inside(to), min(old.1, new.1) < InspectorView.width { mask(inspector, old, new, time) }
    }

    private func mask(_ view: NSView, _ old: (CGFloat, CGFloat), _ new: (CGFloat, CGFloat), _ time: CGFloat) {
        let mask = CALayer()
        mask.backgroundColor = .black
        mask.frame = CGRect(x: new.0, y: 0, width: new.1 - new.0, height: view.bounds.height)
        for (path, from, to) in [("position.x", (old.0 + old.1) / 2, (new.0 + new.1) / 2), ("bounds.size.width", old.1 - old.0, new.1 - new.0)] { Self.move(mask, path, from, to, time, key: path) }
        view.layer?.mask = mask
    }

    private func still() {
        for own in [stage, inspector] as [NSView] { own.layer?.mask = nil }
        for own in [page, ruler] as [NSView] + Panels.Part.allCases.flatMap({ [view($0), lines[$0]] }).compactMap({ $0 }) { own.layer?.removeAnimation(forKey: Self.key) }
    }

    // MARK: 초점

    /// 본문 → 사이드바 → 속성 패널 → 두컴 AI → 탭 줄을 돈다. 닫힌 판은 건너뛴다. 시스템 설정에서 키보드 탐색을 켠 사람에게는 도구 줄도 있다.
    func moveFocus(_ way: Int) {
        let panes = [main] + (panels.sidebar ? [sidebar] : []) + (panels.inspector ? [inspector] : []) + (panels.assist ? [assist].compactMap { $0 } : []) + (KeyboardNavigation.isOn() ? [tools] : []) + [tabs]
        let here = panes.firstIndex { FocusOrder.holds($0, in: window) } ?? 0
        switch panes[(here + way + panes.count) % panes.count] {
        case sidebar: sidebar.takeFocus()
        case inspector: inspector.takeFocus()
        case tools: tools.takeFocus()
        case tabs: tabs.takeFocus()
        case let own as AssistPanel: own.takeFocus()
        default: window?.makeFirstResponder(main)
        }
    }

    // MARK: ⌘K

/// 낮거나 좁은 창에서는 그만큼 줄인다. 넘치면 아래의 결과가 창 밖으로 잘린다.
    private var paletteFrame: CGRect {
        let (bar, height) = (TabBarView.height, bounds.height - TabBarView.height)
        let size = PaletteView.size(in: CGSize(width: bounds.width - 16, height: height - 16))
        return CGRect(origin: NSPoint(x: ((bounds.width - size.width) / 2).rounded(), y: bar + min(64, max(8, height - size.height - 8))), size: size)
    }
    var isPaletteOpen: Bool { palette != nil }

    /// 배치를 다시 했다.
    var onLayout: () -> Void = {}

    /// 본문이 보이는 자리. 옆의 판과 띠와 눈금자는 뺀다.
    var paperRoom: CGRect {
        var whole = convert(scroll.contentView.bounds, from: scroll.contentView)
        // 좁은 윈도우에서 본문 위에 겹쳐 뜬 두컴 AI의 판
        if let assist, !assist.isHidden, assist.frame.minX > whole.minX, assist.frame.minX < whole.maxX { whole.size.width = assist.frame.minX - whole.minX }
        return whole
    }

    /// 바뀐 줄의 판을 `line`의 바로 아래에 띄운다. 아래에 자리가 없으면 위이고, `table`이 있으면 그 표의 가까운 쪽 바깥이다. 그 줄은 가리지 않는다.
    func float(_ own: ChangePeek, near line: CGRect, clearing table: CGRect?) {
        let room = paperRoom.insetBy(dx: 8, dy: 6)
        own.scroller = scroll
        let gap: CGFloat = 5
        // 아래나 위 가운데 넓은 쪽에는 들어가야 한다.
        let size = own.fitted(in: CGSize(width: min(room.width, ChangePeek.widest), height: max(room.maxY - line.maxY, line.minY - room.minY) - gap))
        /// 이것을 가리지 않는 위와 아래의 자리
        func spots(_ avoided: CGRect) -> [CGFloat] {
            let (below, above) = (avoided.maxY + gap, avoided.minY - gap - size.height)
            let isNearTop = line.midY - avoided.minY < avoided.maxY - line.midY
            let all = table == nil || !isNearTop ? [below, above] : [above, below]
            return all.filter { $0 >= room.minY && $0 + size.height <= room.maxY }
        }
        // 표가 화면보다 크면 줄만 피한다. 거기도 자리가 없으면 넓은 쪽에 붙인다.
        let y = table.flatMap { spots($0).first } ?? spots(line).first ?? (line.midY < room.midY ? room.maxY - size.height : room.minY)
        let x = max(8, min(max(room.minX, line.minX - 6), room.maxX - size.width))
        own.translatesAutoresizingMaskIntoConstraints = true
        own.frame = CGRect(origin: CGPoint(x: x, y: y), size: size)
        addSubview(own, positioned: .above, relativeTo: status)
        own.layoutSubtreeIfNeeded()
    }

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

/// 도구 줄과 리본이 놓이는 바닥. 도구가 리본의 탭 줄 위에 겹쳐 있어, 화면을 읽어 주는 차례를 보이는 차례(도구 먼저)로 따로 정한다.
private final class Bar: Surface {
    private let order: [NSView]
    init(_ order: [NSView]) {
        self.order = order
        super.init(Palette.frame)
    }
    override func accessibilityChildren() -> [Any]? { order.filter { !$0.isHidden } }
    /// 간결 구성에서 도구 사이의 빈 곳. 리본이 있으면 리본이 받는다.
    override func mouseDown(with event: NSEvent) { TitleBar.press(event, in: window) }
}

/// 본문이 놓이는 바닥. 빈 곳은 누르지 못한다.
private final class Stage: NSView {
    override var isFlipped: Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        return hit === self ? nil : hit
    }
}
