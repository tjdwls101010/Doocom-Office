import AppKit
import DesignSystem
import DoocomKit

/// 문서 창. 본문과 도구가 모두 여기에 일을 맡기고, 상태가 바뀌면 한꺼번에 고친다.
@MainActor
final class DocumentWindowController: NSWindowController, CommandHost, TabMember {
    let session: EngineSession
    let preferences: Preferences
    let fonts: FontCatalog
    let pageView: PageView
    private(set) var state = DocumentState()
    private(set) var recognizer: ShortcutRecognizer
    private(set) lazy var workspace = WorkspaceView(page: pageView, host: HostLink(self), source: self, gridZoom: preferences.gridZoom)
    /// 이 창의 화면 구성. 처음에는 설정을 따르고, 바꾸면 다음 창도 따르게 설정에 적는다.
    private(set) var options: ViewOptions
    /// F3을 잇달아 누른 횟수
    var blockPresses = 0
    var dialog: DialogController?
    /// 떠 있는 서식 맞추기
    var looks: LookMatchPanel?
    /// 뒤에서 하고 있는 내보내기. 문서가 갖고, 문서 없는 창이면 창이 갖는다.
    var exporting: ExportJob? {
        get { (document as? HancomDocument)?.exporting ?? ownExport }
        set { if let own = document as? HancomDocument { own.exporting = newValue } else { ownExport = newValue } }
    }
    private var ownExport: ExportJob?
    private var isRefreshing = false
    /// 속성과 두컴 AI 가운데 하나가 물러나는 까닭으로 이 창에서 한 말
    var yielding: String?
    /// 칠 때마다 디스크에 묻지 않게, 파일이 바뀌었을 수 있을 때만 다시 본다.
    private var isFileLocked = false
    private var contentIsStale = true
    private var missingFonts: [MissingFont] = []
    /// 버린 작업을 마지막으로 살핀 때의 기록 수와, 마지막으로 알린 것
    private var (told, toldDropped): (UInt64?, UInt64?) = (nil, nil)
    /// 두컴 AI가 답하는 동안 기록 목록에서 다른 때로 갔다.
    private var leftWhileWorking = false
    /// 뒤의 탭에 있는 동안 시작한 비교를 아직 보이지 않았다.
    var owesComparison = false
    /// 문서가 바뀌었는데 바뀐 곳을 아직 다시 세지 않았다.
    var (owesCount, owesReview) = (false, false)
    /// 지난 때와 비교하는 동안에만 있다.
    var comparing: Comparing?
    var isComparing: Bool { comparing != nil }
    private(set) lazy var peeker = ChangePeeker(self)
    /// 비교하려고 읽고 있는 파일
    var otherFile: URL?
    /// 두컴 AI를 켰을 때만 있다.
    var assistant: Assistant?
    /// 쓰는 일의 어디쯤인지 마지막으로 물은 답
    var stage: (at: [Int], now: DocumentStage)?
    /// 마지막으로 글쇠를 누른 때. 두컴 AI의 결과는 손이 쉴 때 넣는다.
    var lastTyped: TimeInterval = 0
    /// 모든 쪽 보기를 열기 전에 본문이 보던 자리(쪽과 그 위의 점)
    var reading: (page: Int, point: CGPoint)?

    init(session: EngineSession, preferences: Preferences) {
        (self.session, self.preferences, fonts) = (session, preferences, FontCatalog(session))
        options = preferences.view
        recognizer = ShortcutRecognizer(keymap: preferences.keymap)
        pageView = PageView(session: session)
        let window = DocumentWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1240, height: 900),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: true
        )
        window.page = pageView
        super.init(window: window)
        missingFonts = session.missingFonts
        state = readState()
        window.minSize = NSSize(width: 640, height: 420)
        window.collectionBehavior.insert(.fullScreenPrimary)
        window.titlebarAppearsTransparent = true
        // 이름은 탭에 있다.
        window.titleVisibility = .hidden
        // 도구는 내용 안의 줄(`ToolRow`)에 있다. 비워 둔 도구 막대는 제목 막대의 높이(40)와 신호등의 자리만 정한다.
        window.toolbar = NSToolbar()
        window.toolbarStyle = .unifiedCompact
        window.contentView = workspace
        Backdrop.dress(window)
        window.setFrame(CGRect(origin: window.frame.origin, size: Self.size(preferences.windowSize, on: window.screen ?? .main)), display: false)
        window.center()
        shouldCascadeWindows = true
        window.initialFirstResponder = pageView
        // 배율과 보일 자리는 본문의 크기로 정한다. 크기가 없을 때 정하면 폭 맞춤이 가장 작은 배율이 되고 본문이 조금 굴러가 있다.
        workspace.layoutSubtreeIfNeeded()
        pageView.delegate = self
        pageView.arrange(spread: options.spread, paged: options.paged)
        if preferences.fit == .none { pageView.setZoom(preferences.zoom) } else { pageView.fit(preferences.fit) }
        pageView.spelling.isOn = preferences.spelling
        showOverlays()
        workspace.ruler.onChange = { [weak self] in self?.run($0) }
        workspace.ruler.onDrag = { [weak self] own in self?.pageView.ruling = own.map { (CGFloat($0.points), $0.reading) } }
        pageView.cancelsElsewhere = { [weak self] in self?.workspace.ruler.cancelDrag() ?? false }
        workspace.ruler.onRefuse = { [weak self] in self?.say($0, isUrgent: true) }
        workspace.banner.onSave = { [weak self] warning in
            // 단추가 가져간 초점을 먼저 돌려준다. 저장이 실패하거나 취소돼도 이어서 칠 수 있어야 한다.
            self?.returnToDocument()
            let document = self?.document as? HancomDocument
            switch warning { case .noRecoveryCopy: document?.save(nil as Any?); case .recoveredWithLoss: document?.saveAs(nil) }
        }
        workspace.grid.onKey = { [weak self] event in self.map { $0.pageView($0.pageView, handles: event) } ?? false }
        workspace.grid.onOpen = { [weak self] in self?.leaveAllPages(to: $0) }
        workspace.grid.onClose = { [weak self] in self?.leaveAllPages() }
        workspace.grid.onSelect = { [weak self] in self?.scheduleRefresh() }
        workspace.grid.onZoom = { [weak self] in
            guard let self else { return }
            self.preferences.gridZoom = self.workspace.grid.zoom
            self.scheduleRefresh()
        }
        workspace.onLayout = { [weak self] in self?.peeker.scrolled() }
        workspace.compareBar.onGo = { [weak self] in self?.peeker.go($0, .bar) }
        workspace.compareBar.onEnd = { [weak self] in self?.endComparing() }
        workspace.sidebar.compare.onOpen = { [weak self] in self?.openDifference($0) }
        workspace.sidebar.compare.onReturn = { [weak self] in self?.returnToDocument() }
        workspace.sidebar.compare.onRevert = { [weak self] in self?.revertDifference($0) }
        workspace.banner.onClose = { [weak self] in self?.returnToDocument() }
        window.adoptCloseButton()
        listen(to: workspace.tabs)
        for (name, act) in [(NSWindow.willEnterFullScreenNotification, #selector(entersFullScreen)), (NSWindow.didEnterFullScreenNotification, #selector(enteredFullScreen)), (NSWindow.willExitFullScreenNotification, #selector(exitsFullScreen))] { NotificationCenter.default.addObserver(self, selector: act, name: name, object: window) }
        NotificationCenter.default.addObserver(self, selector: #selector(moves), name: NSWindow.willMoveNotification, object: window)
        NotificationCenter.default.addObserver(self, selector: #selector(resized), name: NSWindow.didResizeNotification, object: window)
        NotificationCenter.default.addObserver(self, selector: #selector(becameKey), name: NSWindow.didBecomeKeyNotification, object: window)
        NotificationCenter.default.addObserver(self, selector: #selector(preferencesChanged), name: Preferences.changed, object: preferences)
        NotificationCenter.default.addObserver(self, selector: #selector(shortcutsChanged), name: Preferences.shortcutsChanged, object: preferences)
        pageViewDidChange(contentChanged: true)
        fitAssistant()
        refreshNow()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    var keymap: Keymap { recognizer.keymap }

    /// 공유할 곳을 고르는 창이 붙을 자리
    ///
    /// 좁아서 단추가 없으면 도구 줄의 오른쪽 끝이다. 본문은 창보다 훨씬 길어 거기에 붙이면 화면 밖에 뜬다.
    var shareAnchor: (view: NSView, rect: CGRect) { let own = workspace.tools.button("file.share") ?? workspace.tools.button("view.inspector") ?? workspace.tools; return (own, own.bounds) }

    /// 파일의 자리나 권한이 바뀌었을 수 있다: 열었을 때, 저장한 뒤, 이름을 바꾼 뒤, Finder에 다녀온 뒤.
    @objc func checkFile() {
        let now = (document as? HancomDocument)?.isFileLocked ?? false
        guard now != isFileLocked else { return }
        isFileLocked = now
        scheduleRefresh()
    }

    override var document: AnyObject? { didSet { checkFile() } }

    @objc private func moves() { window.map(TabDrag.follow) }

    @objc private func becameKey() {
        Tabs.last = window
        checkFile()
        followTabs()
        // 그사이 다른 윈도우가 생기거나 없어졌으면 윈도우 메뉴에서 되는 것이 달라진다.
        if state.windows != Tabs.shown().count { scheduleRefresh() }
    }

    /// 새 탭이나 새 윈도우로 처음 보인다. 다른 데스크탑의 윈도우에 탭으로 들어가면 화면이 옮겨 간 뒤에 보인다.
    override func showWindow(_ sender: Any?) {
        guard let window, !Tabs.awaits(window) else { return }
        guard !isPlaced, !window.isVisible, !window.isMiniaturized, Tabs.all(with: window).count < 2, preferences.opensTabs else { return appear(sender) }
        // 기다리는 동안 저장 시점으로 복귀하면 윈도우와 컨트롤러가 새것이 된다. 그때의 것을 보인다.
        Tabs.place(window) { ($0.windowController as? DocumentWindowController)?.appear(sender) }
    }

    private func appear(_ sender: Any?) {
        isPlaced = true
        window.map(Tabs.select)
        super.showWindow(sender)
        followTabs()
        DocumentController.onShow()
    }

    /// 있을 곳이 정해졌는가
    var isPlaced = false

    // MARK: 탭

    private weak var group: NSWindowTabGroup?
    private var groupWatch: [NSKeyValueObservation] = []
    private var (wasShown, wasAlone) = (true, true)
    /// 묶음을 따라 저절로 된 크기. 사람이 바꾸면 비운다.
    var followedSize: CGSize?

    /// 묶음에서 앞으로 나왔거나 뒤로 갔거나 다른 묶음이 되었는지 본다. 우리가 바꾼 것은 `Tabs`가 부르고, macOS가 바꾼 것(탭 막대, 되살림)은 지켜보다 안다.
    func followTabs() {
        guard let window, !Tabs.isMoving else { return }
        if window.tabGroup !== group {
            group = window.tabGroup
            groupWatch = group.map { own in
                [own.observe(\.windows) { [weak self] _, _ in MainActor.assumeIsolated { self?.followTabs() } }, own.observe(\.selectedWindow) { [weak self] _, _ in MainActor.assumeIsolated { self?.followTabs() } }]
            } ?? []
            // 함께 묶인 것도 지켜보게 한다. macOS가 묶은 것이면 아무도 모르고 있다.
            for own in Tabs.all(with: window) where own !== window { own.member?.followTabs() }
        }
        invalidateRestorableState()
        // 전체 화면의 묶음에서 떨어져 나왔으면 보통 윈도우다.
        if Tabs.all(with: window).count < 2, !isEntering { showFullScreen(window.styleMask.contains(.fullScreen)) }
        let isShown = Tabs.isShown(window)
        if isShown != wasShown || groupWatch.isEmpty != wasAlone {
            (wasShown, wasAlone, followedSize) = (isShown, groupWatch.isEmpty, window.frame.size)
            if isShown { workspace.tabs.lookForPointer() }
            if !isShown { leave() }
            followPanels(isShown: isShown)
            // 뒤에 있는 동안 비교가 시작됐다. 탭을 다 바꾼 뒤에 연다.
            if isShown, owesComparison { RunLoop.main.perform(inModes: [.common]) { [weak self] in MainActor.assumeIsolated { self?.revealComparison() } } }
        }
        // 뒤의 탭에서 끝난 답은 아직 보지 않은 것이다. 앞으로 나왔으면 본 것이라, 목록보다 먼저 거둔다.
        assistant?.isShown = isShown && state.panels.assist
        showOpen()
        if state.tabs != Tabs.documents(with: window).count || state.assist.hasNews != assistant?.hasNews ?? false { scheduleRefresh() }
    }

    /// 떠 있는 모양 창은 제 문서를 따라 숨고 돌아온다.
    func followPanels(isShown: Bool) {
        guard let window else { return }
        for own in [dialog?.floating, looks?.floating] { own?.follow(window, isShown: isShown) }
    }

    var landing: (any TabLanding)? { workspace.tabs }

    // MARK: 열린 문서

    /// 목록에서 이 문서의 줄
    private var openDocument: OpenDocument {
        let own = document as? NSDocument
        let mark: OpenDocument.Mark? = state.assist.isWorking ? .working : state.assist.left > 0 ? .toCheck(state.assist.left) : assistant?.hasNews == true ? .news : own?.isDocumentEdited == true ? .unsaved : nil
        return OpenDocument(id: ObjectIdentifier(self), name: (own?.fileURL?.deletingPathExtension().lastPathComponent).map(FileRename.shown) ?? own?.displayName ?? "문서", file: own?.fileURL, mark: mark, saved: own?.fileURL == nil ? nil : (own as? HancomDocument)?.savedAt, isEdited: own?.isDocumentEdited == true, bound: state.bound?.told, isLocked: !state.engine.editable || isFileLocked)
    }
    private var toldOpen: OpenDocument?

    /// 이 문서의 이름이나 상태가 달라졌으면, 앞에 보이는 탭의 목록에 바로 나온다.
    private func tellOpen() {
        hideTabBar()
        let now = openDocument
        guard now != toldOpen, let window else { return }
        toldOpen = now
        for own in Tabs.all(with: window) { (own.windowController as? DocumentWindowController)?.showOpen() }
    }

    /// 함께 묶인 문서들을 탭 줄에 보인다. 뒤의 탭은 앞으로 나올 때(`comeForward`) 고친다.
    func showOpen(evenBehind: Bool = false) {
        guard let window, evenBehind || Tabs.isShown(window) else { return }
        let all = Tabs.all(with: window).compactMap { ($0.windowController as? DocumentWindowController)?.openDocument }
        workspace.tabs.show(OpenDocument.told(apart: all), current: ObjectIdentifier(self))
        hideTabBar()
    }

    /// macOS의 탭 막대는 늘 감춘다. 탭 줄이 대신한다. 막대는 macOS가 다시 만들기도 해서 볼 때마다 맞춘다.
    private func hideTabBar() {
        for own in window?.titlebarAccessoryViewControllers ?? [] {
            if !own.isHidden { own.isHidden = true }
            // 감춰도 화면을 읽어 주는 기능에는 남아, 탭이 두 벌로 읽힌다.
            own.view.setAccessibilityElement(false)
            own.view.setAccessibilityChildren([])
        }
    }

    // MARK: 전체 화면

    /// 전체 화면의 도구 막대는 따로 뜬 윈도우라 비어 있어도 탭 줄을 덮고 누름을 가져간다. 들어가 있는 동안 거둔다. 묶음의 윈도우는 저마다 앞에 나올 때 들어가므로, 미리 모두 맞춘다.
    @objc private func entersFullScreen() {
        isEntering = true
        fitFullScreen(true)
    }
    @objc private func enteredFullScreen() { isEntering = false }
    private var isEntering = false
    @objc private func exitsFullScreen() { fitFullScreen(false) }
    private func fitFullScreen(_ isIn: Bool) {
        for case let own as DocumentWindowController in (window.map(Tabs.all) ?? []).map(\.windowController) { own.showFullScreen(isIn) }
    }
    private func showFullScreen(_ isIn: Bool) {
        if window?.toolbar?.isVisible != !isIn { window?.toolbar?.isVisible = !isIn }
        workspace.tabs.hidesLights = isIn
    }

    /// 앞의 탭이 되기 직전에, 떠나는 탭과 크기와 목록을 맞춰 둔다. 보인 뒤에 맞추면 목록이 움직인다.
    func comeForward(from other: any TabMember) {
        if let window, let frame = other.window?.frame, window.frame != frame, window.attachedSheet == nil { window.setFrame(frame, display: false) }
        showOpen(evenBehind: true)
        if let other = other as? DocumentWindowController {
            workspace.tabs.follow(other.workspace.tabs)
            showFullScreen(other.workspace.tabs.hidesLights)
        }
        workspace.layoutSubtreeIfNeeded()
    }

    private func listen(to tabs: TabBarView) {
        let find = { [weak self] (id: ObjectIdentifier) in self?.window.map(Tabs.all)?.first { $0.windowController.map(ObjectIdentifier.init) == id } }
        tabs.onHome = { NSApplication.shared.actions?.act(.start) }
        tabs.onPick = { id in
            guard let window = find(id) else { return }
            Tabs.select(window)
            // 언제나 읽고 쓰던 자리에서 잇는다.
            (window.windowController as? DocumentWindowController)?.returnToDocument()
        }
        tabs.onClose = { id in
            guard let window = find(id) else { return false }
            let document = window.windowController?.document as? NSDocument
            window.performClose(nil)
            return document?.windowControllers.isEmpty ?? !window.isVisible
        }
        tabs.onRename = { id in find(id).map(Self.rename) }
        tabs.menuOf = { id in find(id).map(Self.tabMenu) }
        tabs.folderMenuOf = { id in find(id).flatMap { ($0.windowController?.document as? NSDocument)?.fileURL }.map(Self.folderMenu) }
        tabs.onAdd = { [weak self] button in self?.popAddMenu(button) }
        tabs.onHold = { [weak self] held in
            for case let own as DocumentWindowController in (self?.window.map(Tabs.all) ?? []).map(\.windowController) { own.workspace.tabs.hold(held) }
        }
        tabs.windowOf = find
        tabs.barOf = { id in (find(id)?.windowController as? DocumentWindowController)?.workspace.tabs }
        tabs.onMove = { [weak self] id, index in
            guard let window = find(id), let host = self?.window else { return }
            TabDrag.begin(window, at: window.frame.origin)
            TabDrag.end(at: window.frame.origin, wasTaken: TabDrag.drop(into: host, at: index))
        }
        tabs.onLeave = { [weak self] in self?.returnToDocument() }
    }

    /// 이 문서의 탭으로 가서 이름을 고치게 한다.
    private static func rename(_ window: NSWindow) {
        Tabs.select(window)
        (window as? DocumentWindow)?.editTitle()
    }

    private static func tabMenu(_ window: NSWindow) -> NSMenu {
        let menu = NSMenu()
        // 하나뿐이면 뗄 것도 남길 것도 없다.
        let isAlone = Tabs.documents(with: window).count < 2
        menu.autoenablesItems = false
        menu.addItem(ActItem("새로운 윈도우로 탭 이동") { Tabs.detach(window) })
        menu.items.last?.isEnabled = !isAlone
        menu.addItem(.separator())
        menu.addItem(ActItem("탭 닫기") { window.performClose(nil) })
        menu.addItem(ActItem("다른 탭 닫기") { Closing.start(.otherTabs, at: window) })
        menu.items.last?.isEnabled = !isAlone
        menu.addItem(.separator())
        menu.addItem(ActItem("이름 변경…") { rename(window) })
        if let file = (window.windowController?.document as? NSDocument)?.fileURL {
            menu.addItem(ActItem("파일 경로 복사") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(file.path, forType: .string)
            })
            menu.addItem(ActItem("Finder에서 보기") { NSWorkspace.shared.activateFileViewerSelecting([file]) })
        }
        return menu
    }

    /// 파일이 든 폴더들. 가까운 것이 위다. 고르면 Finder에서 연다.
    private static func folderMenu(_ file: URL) -> NSMenu {
        let menu = NSMenu()
        var own = file
        while own.path != "/" {
            let here = own
            let item = ActItem(FileManager.default.displayName(atPath: here.path)) { if here == file { NSWorkspace.shared.activateFileViewerSelecting([file]) } else { NSWorkspace.shared.open(here) } }
            item.image = NSWorkspace.shared.icon(forFile: here.path)
            item.image?.size = NSSize(width: 16, height: 16)
            menu.addItem(item)
            own = own.deletingLastPathComponent()
        }
        return menu
    }

    private func popAddMenu(_ button: NSView) {
        let menu = NSMenu()
        for id in ["file.new", "file.template", "file.open"] as [CommandID] { menu.addItem(MainMenu.item(CommandTable[id], keymap: keymap)) }
        Self.popUp(menu, NSPoint(x: 0, y: button.bounds.maxY + 4), button)
    }

    /// 다른 탭으로 떠난다. 조합하던 글자가 다음 문서에 이어지지 않게, 글쇠가 옮겨 갔다는 알림을 기다리지 않고 넣는다.
    func leave() {
        workspace.tabs.finishNaming()
        peeker.hide()
        pageView.finishComposing()
        // 찾기 칸이나 두컴 AI에게 적던 글
        if let own = window?.firstResponder as? NSTextView, own.hasMarkedText() {
            own.unmarkText()
            own.inputContext?.discardMarkedText()
        }
        forgetStroke()
    }

    /// 다른 탭과 창틀의 모습을 맞춘다. 탭을 바꿀 때마다 리본과 사이드바가 나타났다 사라지면 화면이 튄다. 새 창이 따를 것은 아니라 설정에는 적지 않는다.
    func wear(_ other: ViewOptions) {
        guard (options.layout, options.ribbonOpen, options.sidebar, options.ruler) != (other.layout, other.ribbonOpen, other.sidebar, other.ruler) else { return }
        restoreOptions { ($0.layout, $0.ribbonOpen, $0.sidebar, $0.ruler) = (other.layout, other.ribbonOpen, other.sidebar, other.ruler) }
    }

    /// 탭이 둘 이상이면 ⌃⇥는 초점이 어디에 있든 탭을 바꾼다. 하나면 본문이나 칸이 전처럼 받는다.
    func takesTabKey(_ event: NSEvent) -> Bool {
        guard state.tabs > 1, !recognizer.isWaiting, !isCovered, let id = keymap.command(for: Shortcut(strokes: [KeyStroke(event)])), Self.tabSteps.contains(id) else { return false }
        perform(id)
        return true
    }

    private static let tabSteps: [CommandID] = ["window.tab.next", "window.tab.previous"]

    /// macOS의 탭 막대에 있는 +
    override func newWindowForTab(_ sender: Any?) { window.map { (NSDocumentController.shared as? DocumentController)?.make(.blank, beside: $0) } }

    @objc private func preferencesChanged() {
        pageView.spelling.isOn = preferences.spelling
        pageView.spelling.schedule(in: pageView)
        fitAssistant()
        workspace.assist?.update()
        refreshNow()
    }

    @objc private func shortcutsChanged() {
        recognizer = ShortcutRecognizer(keymap: preferences.keymap)
        // 단추의 도움말이 단축키를 말한다. 상태줄은 문서의 상태가 그대로면 다시 그리지 않는다.
        refreshNow()
        workspace.tools.tellKeys(state)
        workspace.status.tellKeys()
        workspace.sidebar.tellKeys()
    }

    /// 이 창의 모습을 바꾼다. 다른 창은 그대로이고, 다음에 여는 창이 따른다.
    func setOptions(_ options: ViewOptions) {
        guard options != self.options else { return }
        preferences.view.take(options, from: self.options)
        self.options = options
        showOverlays()
        refreshNow()
        for own in window.map(Tabs.all) ?? [] where own !== window { own.member?.wear(options) }
    }

    /// 화면에만 얹는 것들
    private func showOverlays() {
        (pageView.marks.showsSigns, pageView.marks.showsLines, pageView.lineNumbers.isOn) = (options.marks, options.bareLines, options.lineNumbers)
        pageView.arrange(spread: options.spread, paged: options.paged)
        pageView.needsDisplay = true
    }

    /// 앱을 다시 켜며 되살린 모습. 새 창이 따를 것은 아니라 설정에는 적지 않는다.
    func restoreOptions(_ change: (inout ViewOptions) -> Void) {
        change(&options)
        showOverlays()
        refreshNow()
    }

    // MARK: 상태를 화면에

    /// 이 Mac에 없는 글꼴을 다시 읽는다. 문서를 처음부터 보므로, 치는 동안이 아니라 손이 쉴 때 한다.
    @objc func readFonts() {
        let now = session.missingFonts
        guard now != missingFonts else { return }
        missingFonts = now
        scheduleRefresh()
    }

    /// 한 번 치는 동안 여러 번 바뀌어도 화면은 한 번만 고친다.
    func scheduleRefresh() {
        guard !isRefreshing else { return }
        isRefreshing = true
        DispatchQueue.main.async { [weak self] in self?.refreshNow() }
    }

    private func readState() -> DocumentState {
        var own = DocumentState(reading: session, view: options, width: Double(window?.contentView?.bounds.width ?? 1240), zoom: pageView.zoom, fit: pageView.fit, spelling: preferences.spelling, trying: trying?.title, missingFonts: missingFonts, grid: options.allPages ? workspace.grid : nil)
        own.pane = workspace.sidebar.pane
        own.hasFile = (document as? NSDocument)?.fileURL != nil
        own.canUpdate = Updates.shared.isAvailable
        (own.tabs, own.windows) = (window.map { max(1, Tabs.documents(with: $0).count) } ?? 1, Tabs.shown().count)
        own.bound = .init(isEditable: own.engine.editable, isFileLocked: isFileLocked, lock: own.engine.lock)
        own.isComparing = comparing != nil
        own.hasChanges = !changes.isEmpty
        own.saved = own.hasFile ? (document as? HancomDocument)?.savedAt : nil
        if let assistant { own.assist = AssistState(isOn: true, hasNews: assistant.hasNews, isWorking: assistant.isWorking, left: assistant.report?.spots.count ?? 0) }
        return own
    }

    /// 화면은 다음 차례에 고치므로, 방금 한 일까지 말하려면 새로 읽는다.
    var stateNow: DocumentState { readState() }

    func refreshNow() {
        isRefreshing = false
        let before = state.context
        // 열어 두었어도 폭이 모자라 숨은 동안 답이 끝나면 점이 켜져야 한다.
        assistant?.isShown = PanelRule.visible(options, width: workspace.bounds.width).assist && window.map(Tabs.isShown) ?? true
        state = readState()
        Announcer.say(Self.told(from: before, to: state.context), from: pageView)
        invalidateRestorableState()
        // 상태줄이 보이는 말이다. 윈도우 메뉴와 화면을 읽어 주는 기능은 여기서 읽는다.
        window?.subtitle = state.bound?.told ?? ""
        pageView.handles.selected = state.context.isObjectPicked ? state.context.object?.object : nil
        workspace.update(state)
        if state.panels.right.count == 2, let yielding, workspace.status.message?.text == yielding { say(nil) }
        if state.context != before { workspace.assist?.selectionChanged() }
        tellOpen()
        workspace.followScroll()
        if contentIsStale {
            contentIsStale = false
            NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(reloadSidebar), object: nil)
            // 개요와 쪽 축소판은 치는 동안 따라오지 않아도 된다.
            perform(#selector(reloadSidebar), with: nil, afterDelay: 0.4)
        }
    }

    /// 커서가 다른 칸에 들어갔거나, 셀 블록이나 개체를 골랐을 때 할 말. 눈으로는 칠해진 것을 보고 안다.
    static func told(from old: SelectionContext, to new: SelectionContext) -> String? {
        guard new != old else { return nil }
        if new.isObjectPicked { return new.object.map { "\(Dialogs.objectNames[$0.kind] ?? "개체") 선택됨" } }
        if let span = new.selected.cells.flatMap(CellSpan.init) {
            let (first, last) = ("\(span.rows.lowerBound)행 \(span.columns.lowerBound)열", "\(span.rows.upperBound)행 \(span.columns.upperBound)열")
            return first == last ? "\(first) 선택됨" : "\(first)부터 \(last)까지 선택됨"
        }
        guard new.table != nil else { return old.table == nil ? nil : "표를 벗어남" }
        return new.table != old.table || new.cell != old.cell ? (old.table == nil ? "표, " : "") + (new.cellName?.spoken ?? "") : nil
    }

    @objc private func reloadSidebar() { workspace.sidebar.reload() }

    func say(_ text: String?, isUrgent: Bool = false) {
        // 내보내는 동안에는 진행을 지우지 않는다. 할 말이 있으면 보이고, 다음 쪽에서 진행이 돌아온다.
        if text == nil, exporting != nil { return }
        workspace.status.say(text, isUrgent: isUrgent)
    }

    /// 까닭이 풀리거나 사람이 닫을 때까지 본문 위에 남는 경고
    func warn(_ warning: Warning, _ text: String) { workspace.banner.show(warning, text) }

    /// 경고의 까닭이 풀렸다.
    func settle(_ warning: Warning) { workspace.banner.show(warning, nil) }

    // MARK: 명령

    /// 단추·메뉴·단축키·⌘K가 모두 이 길로 온다.
    func perform(_ id: CommandID) {
        forgetStroke()
        let command = CommandTable[id]
        if case .screen(.nextDifference) = command.action {} else { peeker.hide() }
        // 치던 글을 되돌리는 것은 그 칸의 일이다.
        // 이전 시점에서 치던 것을 넣으면 돌아갈 이후 작업이 버려진다. ⌘K도 그 명령을 고르러 가는 길이라, 여는 순간에 넣지 않는다.
        let drops = (command.needs.contains(.later) || command.id == "view.palette") && session.state?.leftBehind ?? 0 > 0 && command.unavailable(in: state) == nil
        if drops {
            dropTyping()
        } else if !command.needs.contains(.undo), !command.needs.contains(.redo), NumberField.typing(in: window) != nil {
            NumberField.commitTyping(in: window)
            state = readState()
        }
        if let trying {
            switch command.whileTrying {
            case .goes: break
            case .settles: guard settleTrial() else { return }
            case .cancels: return trying.close()
            case .waits: return trying.comeForward()
            }
        }
        // 부탁을 적던 칸의 되돌리기는 문서에 되돌릴 것이 없어도 된다.
        if let own = window?.firstResponder as? Composer.Input, own.takes(id) { return id == "edit.undo" ? own.undo(nil) : own.redo(nil) }
        if let reason = command.unavailable(in: state) {
            NSSound.beep()
            return say("\(command.name): \(reason)")
        }
        pageView.finishComposing()
        switch command.action {
        case .engine(let call):
            guard attempt(call.named(command.name(in: state))) else { return }
            command.tells?(readState()).map { say($0) }
        case .dialog(let dialog, _): present(dialog)
        case .screen(let action): act(action)
        case .system(let selector):
            let target = window?.firstResponder ?? pageView
            if !target.tryToPerform(selector, with: nil) { NSApplication.shared.sendAction(selector, to: nil, from: self) }
        }
    }

    func run(_ call: EngineCall) { _ = attempt(call) }

    /// 하지 못했으면 까닭을 상태줄에 보이고 거짓을 준다.
    private func attempt(_ call: EngineCall) -> Bool {
        do {
            try runThrowing(call)
            return true
        } catch {
            NSSound.beep()
            say(error.localizedDescription, isUrgent: true)
            return false
        }
    }

    /// 명령이 한 말이 있으면 상태줄에 보이고 돌려준다. 대화상자는 그 말과 실패의 이유를 자기 안에 보인다.
    @discardableResult
    func runThrowing(_ call: EngineCall) throws -> String? {
        // 칸에 치던 수는 이 명령보다 먼저, 치던 때의 자리에 들어간다. 읽을 수 없는 글이면 칸이 알리고 되돌린다.
        NumberField.commitTyping(in: window)
        // 리본의 칸은 초점을 가져가지 않아 조합이 이어지고 있을 수 있다. 확정한 뒤의 자리에 해야 한다.
        pageView.finishComposing()
        // 앞의 입력이 아직 상태에 반영되지 않았을 수 있다. 엉뚱한 범위에 하지 않도록 다시 읽는다.
        state = readState()
        let recorded = session.recorded
        var said: String?
        if state.context.selected.kind == .caret, let set = TypingFormat.set(for: call, state) { try session.setTypingFormat(set) } else {
            said = try session.run(call.operations(state), named: call.name)["said"]?.array.map { $0.compactMap(\.string).map(Wording.forPeople).joined(separator: ". ") }
        }
        say(said)
        pageView.refresh(contentChanged: true)
        // 같은 것을 붙여 바뀐 것이 없으면, 옵션이 되돌릴 것은 그 앞의 편집이다.
        if call.commands == [.textPaste], session.recorded != recorded { showPasteOptions() }
        return said
    }
}

extension DocumentWindowController {
    /// 두 단계 단축키의 첫 키를 기다리던 것을 그만둔다.
    private func forgetStroke() {
        guard recognizer.isWaiting else { return }
        recognizer.reset()
        say(nil)
    }

    func returnToDocument() { window?.makeFirstResponder(workspace.main) }

    /// 대화상자가 떠 있는가. 그동안에는 본문의 기능을 쓰지 않는다.
    var isCovered: Bool { dialog?.isFloating == false || window?.attachedSheet != nil }

    /// 본문 옆에 떠서 고르는 값을 입혀 보이는 창
    var trying: DialogController? { dialog.flatMap { $0.isLive ? $0 : nil } }

    /// 떠 있는 모양 창이 있으면 보이는 대로 받고 닫는다. 받을 수 없는 값이 있으면 창에 까닭을 보이고 거짓을 준다.
    func settleTrial() -> Bool {
        guard let trying else { return true }
        trying.confirm()
        guard self.trying != nil else { return true }
        trying.comeForward()
        return false
    }

    /// 창을 닫거나 앱을 끝내려 한다. 떠 있는 모양 창을 어떻게 할지는 사람이 정한다.
    func holdsClosing(before what: String = "닫기") -> Bool {
        guard let trying else { return false }
        window.map(Tabs.bring)
        trying.comeForward(saying: "\(what) 전에 이 모양을 적용할지 선택하세요: “설정” 또는 “취소”")
        return true
    }

    override func close() {
        if dialog?.isFloating == true { dialog?.close() }
        looks?.close()
        assistant?.close()
        stopReading()
        super.close()
    }
}

extension DocumentWindowController: PageViewDelegate {
    func pageViewHolds(_ view: PageView) -> Bool {
        trying?.comeForward()
        return trying != nil
    }

    func pageViewCancelsTrial(_ view: PageView) -> Bool {
        guard let trying else { return false }
        trying.close()
        return true
    }

    func pageViewDidTry(_ view: PageView) {
        contentIsStale = true
        workspace.contentChanged()
        scheduleRefresh()
    }

    func pageViewStopsKeys(_ view: PageView) { forgetStroke() }
    func pageViewDidTravel(_ view: PageView) { workspace.sidebar.followHistory() }
    /// 앞의 누름으로 바뀐 것을 읽은 뒤에 쓸 수 있는지 본다.
    func pageView(_ view: PageView, performs command: CommandID) {
        refreshNow()
        perform(command)
    }

    func pageView(_ view: PageView, opensMark id: UInt64) {
        // 종이의 표시는 그릴 때마다 새로 세고, 목록은 손이 쉴 때 센다.
        renewChanges()
        if comparing != nil { return revealDifference(id) }
        if !state.panels.assist { toggleAssistant() }
        workspace.assist?.reveal(id)
    }
    func pageView(_ view: PageView, hovers place: ReviewMarks.Place?) { peeker.hover(place) }
    func pageViewIsCovered(_ view: PageView) -> Bool { peeker.isUnderPanel(self) }
    func pageViewDismisses(_ view: PageView) -> Bool { hidePasteOptions() }
    func pageViewHasNothingToLeave(_ view: PageView) { endComparing() }

    func pageView(_ view: PageView, isOutOfSight: Bool) { say(isOutOfSight ? "고치고 있는 머리말이나 꼬리말이 지금은 어느 쪽에도 보이지 않습니다. ⎋를 누르면 본문으로 나옵니다" : nil, isUrgent: isOutOfSight) }

    func pageViewDidChange(contentChanged: Bool) {
        // 되돌려서 처음 내용이 되면 고치지 않은 문서다.
        if contentChanged {
            document?.updateChangeCount(session.isModified ? .changeDone : .changeCleared)
            (document as? HancomDocument)?.recovery?.changed()
            contentIsStale = true
            peeker.hide()
            if session.state?.canRedo == false { leftWhileWorking = false }
            tellDropped()
            workspace.contentChanged()
            // 되돌린 곳이 어느 쪽인지 보인다.
            if options.allPages, case let page = workspace.grid.selected, case let touched = session.touched(near: page...page).map(\.page), !touched.contains(page), let first = touched.first { workspace.grid.select(first) }
            pageView.spelling.schedule(in: pageView)
            readReviewSoon()
            readComparisonSoon()
            looks?.view.documentChanged()
            NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(readFonts), object: nil)
            perform(#selector(readFonts), with: nil, afterDelay: 1, inModes: [.common])
        }
        // 커서만 옮겨도 붙인 자리를 떠난 것이다.
        hidePasteOptions()
        blockPresses = 0
        scheduleRefresh()
    }

    /// 기록 목록에서 돌아간 뒤에 고쳐, 뒤의 작업을 버렸으면 알리고 되살릴 길을 준다. ⌘Z 뒤에 고친 것은 늘 있는 일이라 알리지 않는다.
    private func tellDropped() {
        // 칠 때마다 기록을 읽지 않는다. 버리는 것은 다시 실행할 것이 있다가 없어질 때뿐이다.
        guard state.engine.canRedo, session.state?.canRedo == false, session.recorded != told else { return }
        told = session.recorded
        guard let own = session.history.dropped.first, own.byTravel, own.id != toldDropped else { return }
        toldDropped = own.id
        // 명령은 끝나면서 상태줄에 제 말을 하거나 앞의 말을 지운다. 그 뒤에 알리고, 명령이 한 말은 앞에 남긴다.
        let before = workspace.status.message?.text
        RunLoop.main.perform(inModes: [.common]) { [weak self] in
            MainActor.assumeIsolated {
                guard let self else { return }
                let now = self.workspace.status.message?.text
                let words = [now == before ? nil : now, "이후의 작업 \(own.count)개가 삭제되었습니다"].compactMap { $0 }.joined(separator: " · ")
                self.workspace.status.say(words, act: ("복구", { [weak self] in self?.restoreDropped(own.id) }))
            }
        }
    }

    /// 기록 목록에서 지난 때를 보고 있다. 여기에 두컴 AI의 결과를 넣으면 뒤의 작업이 버려지고, 되살리면 그 결과가 빠진다.
    var isLookingBack: Bool { session.state?.canRedo == true && (leftWhileWorking || comparing != nil || workspace.sidebar.isInHistory) }

    func pageView(_ view: PageView, refused reason: String) {
        NSSound.beep()
        say(reason, isUrgent: true)
    }

    func pageView(_ view: PageView, handles event: NSEvent) -> Bool {
        lastTyped = ProcessInfo.processInfo.systemUptime
        switch recognizer.feed(event, in: ShortcutScope.active(in: session.context ?? SelectionContext())) {
        // 탭이 하나면 이 글쇠는 본문의 것이다(다음 칸으로).
        case .command(let id) where Self.tabSteps.contains(id) && state.tabs < 2: return false
        case .command(let id):
            say(nil)
            perform(id)
        case .waiting(let keys): say("\(keys) 다음 키를 누르세요")
        case .cancelled: say(nil)
        case .unknown(let keys):
            NSSound.beep()
            say("\(keys)는 지정되지 않은 단축키입니다")
        case .pass: return false
        }
        return true
    }

    func pageView(_ view: PageView, run call: EngineCall) { run(call) }
    func pageView(_ view: PageView, menuFor event: NSEvent) -> NSMenu? { ContextMenu.make(for: self, at: view.convert(event.locationInWindow, from: nil)) }
    func pageView(_ view: PageView, allows command: CommandID) -> Bool { CommandTable[command].unavailable(in: state) == nil && !isCovered }

    func pageViewDidScrollOrZoom() {
        peeker.scrolled()
        invalidateRestorableState()
        hidePasteOptions()
        workspace.followScroll()
        pageView.spelling.schedule(in: pageView)
        let panels = PanelRule.visible(options, width: workspace.bounds.width)
        // 본문은 뒤에 있다. 보이는 배율은 모든 쪽 보기의 것이다.
        if options.allPages {
            if state.panels != panels || state.zoom != workspace.grid.shownZoom || state.zoomRange != workspace.grid.zoomRange { scheduleRefresh() }
            return
        }
        // 맞춤이 정한 배율은 이 창의 크기에서만 뜻이 있다.
        if pageView.fit != .none { if state.fit != pageView.fit { preferences.fit = pageView.fit } } else if state.zoom != pageView.zoom || state.fit != .none { preferences.zoom = pageView.zoom }
        if state.zoom != pageView.zoom || state.fit != pageView.fit || state.panels != panels { scheduleRefresh() }
    }
}

extension DocumentWindowController: CommandReceiver, NSMenuItemValidation {
    func performMenuCommand(_ sender: NSMenuItem) { (sender.representedObject as? MenuCommand).map { perform($0.id) } }

    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        guard let own = menuItem.representedObject as? MenuCommand else { return true }
        let command = CommandTable[own.id]
        menuItem.state = command.check?(state) ?? .off
        let reason = command.unavailable(in: state)
        menuItem.toolTip = reason
        return reason == nil && !isCovered
    }
}

extension DocumentWindowController: SidebarSource {
    var outline: [OutlineEntry] { session.outline }
    var pageCount: Int { session.pageCount }
    func pageSize(_ page: Int) -> CGSize { session.pageSize(page) }
    func drawPage(_ page: Int, in context: CGContext) { session.draw(page: page, in: context) }
    var printedNumbers: [String?] { session.printedNumbers }
    func firstLine(ofPage page: Int) -> String? { session.paragraphs(onPages: page...page).lazy.map { $0.text.replacing("\u{FFFC}", with: " ").trimmingCharacters(in: .whitespacesAndNewlines) }.first { !$0.isEmpty }.map { String($0.prefix(60)) } }
    func matches(_ query: FindQuery, limit: Int) throws -> Matches { try session.matches(query.json, limit: limit) }
    var canReplace: Bool { CommandTable["edit.replace"].unavailable(in: state) == nil }
    func replaceAll(_ replacement: Replacement) throws -> String? { try replacement.all(in: self) }
    func replaceOne(_ replacement: Replacement) throws -> String? { try replacement.one(in: self) }
    var version: String { "\(session.recorded) \(session.state?.canRedo ?? false)" }
    func openReplaceDialog() { perform("edit.replace.shape") }

    var isEditable: Bool { session.state?.editable ?? true }
    var historyVersion: UInt64 { session.historyVersion }
    var history: HistoryList { session.history }
    func historyDetail(_ id: UInt64) -> HistoryDetail? { session.historyDetail(id) }
    func travel(to id: UInt64) {
        leaveAllPages(restoring: false)
        (document as? HancomDocument)?.recovery?.keep()
        pageView.travel(to: id)
        // 부탁의 답이 오는 중에 지난 때를 보러 갔으면, 거기에 결과를 넣어 뒤의 작업을 버리지 않는다.
        leftWhileWorking = assistant?.isWorking == true && session.state?.canRedo == true
    }
    /// 이전 시점에서 마지막에 한 일까지 다시 간다.
    func goToLatest() { session.history.steps.last.map { travel(to: $0.id) } }
    func restoreDropped(_ id: UInt64) {
        say(nil)
        leaveAllPages(restoring: false)
        pageView.restoreDropped(id)
    }
    func dropTyping() {
        NumberField.dropTyping(in: window)
        pageView.dropComposing()
    }

    func findNext(_ query: FindQuery, backward: Bool) throws -> Bool {
        if pageViewHolds(pageView) { return true }
        NumberField.commitTyping(in: window)
        pageView.finishComposing()
        guard try session.findNext(query.json, backward: backward) else { return false }
        // 찾은 곳은 본문에서 보인다.
        leaveAllPages(restoring: false)
        pageView.refresh()
        return true
    }

    var selected: (from: String, to: String)? { session.place.map { ($0.from, $0.to) } }

    func go(toPage page: Int) {
        if options.allPages { return workspace.grid.select(page) }
        // 모양 창이 떠 있으면 커서는 두고 보기만 한다.
        if trying == nil {
            NumberField.commitTyping(in: window)
            pageView.finishComposing()
            session.move(toPage: page, point: .zero, extending: false)
            pageView.refresh()
        }
        guard pageView.pageFrames.indices.contains(page) else { return }
        // 크게 보고 있으면 짝의 오른쪽 쪽은 옆으로도 굴려야 보인다.
        let (frame, shown) = (pageView.pageFrames[page], pageView.visibleRect)
        let isBeside = frame.maxX > shown.minX + 40 && frame.minX < shown.maxX - 40
        pageView.scroll(CGPoint(x: isBeside ? shown.minX : max(0, frame.minX - PageView.gap / 2), y: frame.minY - PageView.gap / 2))
    }

    func go(to address: String, _ end: String) {
        if pageViewHolds(pageView) { return }
        NumberField.commitTyping(in: window)
        pageView.finishComposing()
        do { try session.select(from: address, to: end) } catch { return say(error.localizedDescription, isUrgent: true) }
        leaveAllPages(restoring: false)
        pageView.refresh()
    }
}
