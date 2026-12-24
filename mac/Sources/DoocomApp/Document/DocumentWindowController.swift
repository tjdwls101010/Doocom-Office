import AppKit
import DesignSystem
import DoocomKit

/// 문서 창. 본문과 도구가 모두 여기에 일을 맡기고, 상태가 바뀌면 한꺼번에 고친다.
@MainActor
final class DocumentWindowController: NSWindowController, CommandHost {
    let session: EngineSession
    let preferences: Preferences
    let fonts = FontCatalog()
    let pageView: PageView
    private(set) var state = DocumentState()
    private(set) var recognizer: ShortcutRecognizer
    private(set) lazy var workspace = WorkspaceView(page: pageView, host: self, source: self)
    private var toolbar: WindowToolbar?
    /// 이 창의 화면 구성. 처음에는 설정을 따르고, 바꾸면 다음 창도 따르게 설정에 적는다.
    private(set) var options: ViewOptions
    /// 모양 복사로 집어 둔 것
    var pickedFormat: (char: Properties, para: Properties)?
    var dialog: DialogController?
    private var isRefreshing = false
    private var contentIsStale = true

    init(session: EngineSession, preferences: Preferences) {
        (self.session, self.preferences) = (session, preferences)
        options = preferences.view
        recognizer = ShortcutRecognizer(keymap: preferences.keymap)
        pageView = PageView(session: session)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1240, height: 900),
            styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: true
        )
        super.init(window: window)
        state = readState()
        window.minSize = NSSize(width: 640, height: 420)
        window.tabbingMode = .preferred
        window.collectionBehavior.insert(.fullScreenPrimary)
        window.titlebarAppearsTransparent = true
        window.backgroundColor = Palette.chrome
        window.toolbarStyle = .unified
        window.contentView = workspace
        installToolbar()
        window.center()
        shouldCascadeWindows = true
        window.initialFirstResponder = pageView
        pageView.delegate = self
        pageView.setZoom(preferences.zoom)
        pageView.spelling.isOn = options.spelling
        workspace.ruler.onChange = { [weak self] in self?.change($0) }
        NotificationCenter.default.addObserver(self, selector: #selector(preferencesChanged), name: Preferences.changed, object: preferences)
        pageViewDidChange(contentChanged: true)
        refreshNow()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("nib을 쓰지 않는다") }

    var keymap: Keymap { recognizer.keymap }

    private func installToolbar() {
        let own = WindowToolbar(host: self, layout: options.layout)
        toolbar = own
        // 창에 단 뒤에 줄이면 한 번 넘쳐서 `»`가 나타났다 사라진다.
        own.fit(width: workspace.bounds.width)
        window?.toolbar = own.toolbar
    }

    @objc private func preferencesChanged() {
        recognizer = ShortcutRecognizer(keymap: preferences.keymap)
        setOptions(preferences.view)
    }

    func setOptions(_ options: ViewOptions) {
        guard options != self.options else { return }
        let layoutChanged = options.layout != self.options.layout
        self.options = options
        preferences.view = options
        pageView.spelling.isOn = options.spelling
        pageView.spelling.schedule(in: pageView)
        if layoutChanged { installToolbar() }
        refreshNow()
    }

    // MARK: 상태를 화면에

    /// 한 번 치는 동안 여러 번 바뀌어도 화면은 한 번만 고친다.
    private func scheduleRefresh() {
        guard !isRefreshing else { return }
        isRefreshing = true
        DispatchQueue.main.async { [weak self] in self?.refreshNow() }
    }

    private func readState() -> DocumentState { DocumentState(reading: session, view: options, width: Double(window?.contentView?.bounds.width ?? 1240), zoom: pageView.zoom) }

    func refreshNow() {
        isRefreshing = false
        state = readState()
        pageView.handles.selected = state.context.object?.at
        workspace.update(state)
        workspace.followScroll()
        toolbar?.update(state)
        if contentIsStale {
            contentIsStale = false
            NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(reloadSidebar), object: nil)
            // 개요와 쪽 축소판은 치는 동안 따라오지 않아도 된다.
            perform(#selector(reloadSidebar), with: nil, afterDelay: 0.4)
        }
    }

    @objc private func reloadSidebar() { workspace.sidebar.reload() }

    func say(_ text: String?, isUrgent: Bool = false) { workspace.status.say(text, isUrgent: isUrgent) }

    // MARK: 명령

    /// 단추·메뉴·단축키·⌘K가 모두 이 길로 온다.
    func perform(_ id: CommandID) {
        let command = CommandTable[id]
        if let reason = command.unavailable(in: state) {
            NSSound.beep()
            return say("\(command.name): \(reason)")
        }
        pageView.finishComposing()
        switch command.action {
        case .engine(let call): run(call)
        case .dialog(let dialog, _): present(dialog)
        case .screen(let action): act(action)
        case .system(let selector):
            let target = window?.firstResponder ?? pageView
            if !target.tryToPerform(selector, with: nil) { NSApplication.shared.sendAction(selector, to: nil, from: self) }
        }
    }

    func run(_ call: EngineCall) {
        do { try runThrowing(call) } catch {
            NSSound.beep()
            say(error.localizedDescription, isUrgent: true)
        }
    }

    /// 대화상자는 실패의 이유를 자기 안에 보인다.
    func runThrowing(_ call: EngineCall) throws {
        // 리본의 칸은 초점을 가져가지 않아 조합이 이어지고 있을 수 있다. 확정한 뒤의 자리에 해야 한다.
        pageView.finishComposing()
        // 앞의 입력이 아직 상태에 반영되지 않았을 수 있다. 엉뚱한 범위에 하지 않도록 다시 읽는다.
        state = readState()
        try session.run(call.command.rawValue, call.arguments(state))
        say(nil)
        pageView.refresh(contentChanged: true)
        if call.command == .clipboardPaste { showPasteOptions() }
    }

    private func change(_ change: RulerView.Change) {
        switch change {
        case .page(let params): run(EngineCall(.pageSetup, with: params))
        case .paragraph(let params): run(EngineCall(.paraShape, with: params))
        case .tabs(let tabs): run(EngineCall(.paraTabs, with: ["tabs": .array(tabs)]))
        }
    }
}

extension DocumentWindowController: PageViewDelegate {
    func pageViewDidChange(contentChanged: Bool) {
        // 되돌려서 처음 내용이 되면 고치지 않은 문서다.
        if contentChanged {
            document?.updateChangeCount(session.state?.modified == true ? .changeDone : .changeCleared)
            contentIsStale = true
            pageView.spelling.schedule(in: pageView)
            hidePasteOptions()
        }
        scheduleRefresh()
    }

    func pageView(_ view: PageView, refused reason: String) {
        NSSound.beep()
        say(reason, isUrgent: true)
    }

    func pageView(_ view: PageView, handles event: NSEvent) -> Bool {
        switch recognizer.feed(event, inCellBlock: state.context.cells != nil) {
        case .command(let id):
            say(nil)
            perform(id)
        case .waiting(let keys): say("\(keys) 다음 키를 누르세요")
        case .cancelled: say(nil)
        case .unknown(let keys):
            NSSound.beep()
            say("\(keys)는 쓰지 않는 단축키입니다")
        case .pass: return false
        }
        return true
    }

    func pageView(_ view: PageView, run call: EngineCall) { run(call) }
    func pageView(_ view: PageView, menuFor event: NSEvent) -> NSMenu? { ContextMenu.make(for: self, at: view.convert(event.locationInWindow, from: nil)) }
    func pageView(_ view: PageView, allows command: CommandID) -> Bool { CommandTable[command].unavailable(in: state) == nil }

    func pageViewDidScrollOrZoom() {
        workspace.followScroll()
        pageView.spelling.schedule(in: pageView)
        toolbar?.fit(width: workspace.bounds.width)
        let panels = PanelRule.visible(options, width: workspace.bounds.width)
        if state.zoom != pageView.zoom { preferences.zoom = pageView.zoom }
        if state.zoom != pageView.zoom || state.panels != panels { scheduleRefresh() }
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
        // 대화상자가 떠 있는 동안에는 본문의 기능을 쓰지 않는다.
        return reason == nil && window?.attachedSheet == nil
    }
}

extension DocumentWindowController: SidebarSource {
    var outline: [OutlineEntry]? { session.outline }
    var pageCount: Int { session.pageCount }
    func pageSize(_ page: Int) -> CGSize { session.pageSize(page) }
    func drawPage(_ page: Int, in context: CGContext) { session.draw(page: page, in: context) }
    var findsPlainTextOnly: Bool { !state.engineCommands.contains(.replace) }

    func find(_ query: FindQuery) -> [Match] {
        let params: [String: JSONValue] = ["query": .string(query.text), "match_case": .bool(query.matchesCase), "whole_word": .bool(query.wholeWord), "regex": .bool(query.usesPattern)]
        return session.find(params) ?? PlainFind.matches(of: query.text, in: session.paragraphs(query: query.text))
    }

    func go(toPage page: Int) {
        pageView.finishComposing()
        session.move(toPage: page, point: .zero, extending: false)
        pageView.refresh()
        if pageView.pageFrames.indices.contains(page) { pageView.scroll(CGPoint(x: pageView.visibleRect.minX, y: pageView.pageFrames[page].minY - PageView.gap / 2)) }
    }

    func go(to address: String, _ end: String) {
        pageView.finishComposing()
        do { try session.select(from: address, to: end) } catch { return say(error.localizedDescription, isUrgent: true) }
        pageView.refresh()
    }
}

/// 찾는 말이 든 문단에서 그 자리들을 가린다. 엔진의 `find`가 생기기 전까지 쓴다.
enum PlainFind {
    static func matches(of query: String, in paragraphs: [TextParagraph]) -> [Match] {
        paragraphs.flatMap { paragraph in
            let text = paragraph.text as NSString
            var out: [Match] = []
            var start = 0
            while start < text.length {
                let found = text.range(of: query, options: [], range: NSRange(location: start, length: text.length - start))
                guard found.location != NSNotFound else { break }
                start = NSMaxRange(found)
                out.append(Match(from: "\(paragraph.at)@\(found.location)", to: "\(paragraph.at)@\(start)", page: paragraph.page, before: text.substring(to: found.location), match: query, after: text.substring(from: start)))
            }
            return out
        }
    }
}
