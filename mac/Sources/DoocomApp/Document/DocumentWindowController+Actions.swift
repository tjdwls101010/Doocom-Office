import AppKit
import DesignSystem
import DoocomKit
import UniformTypeIdentifiers

/// 창이 스스로 하는 일들
extension DocumentWindowController {
    func act(_ action: ScreenAction) {
        switch action {
        case .start, .templates, .settings, .assistSettings, .about, .update, .shortcutHelp, .website: NSApplication.shared.actions?.act(action)
        case .share: share()
        case .print: printDocument()
        case .exportPDF: export("pdf")
        case .exportPNG: exportPNG()
        case .savePicture: savePicture()
        case .saveAllPictures: saveAllPictures()
        case .exportText(let markdown): export(markdown ? "md" : "txt")
        case .extendSelection: extendSelection()
        case .deleteWord(let forward): pageView.deleteWord(forward: forward)
        case .deleteLine: pageView.deleteLine(whole: true)
        case .deleteToLineEnd: pageView.deleteLine(whole: false)
        case .selectBlock: session.selectBlock() ? pageView.refresh() : NSSound.beep()
        case .selectRows: selectLines { CellSpan(rows: $0.rows, columns: 1...$1.columns) }
        case .selectColumns: selectLines { CellSpan(rows: 1...$1.rows, columns: $0.columns) }
        case .copyFormat: copyFormat()
        case .goToLatest: goToLatest()
        case .matchLooks: matchLooks()
        case .pasteFormat: pasteFormat()
        case .brushFormat: brushFormat()
        case .find: openFind { $0.start(with: $1) }
        case .replace: openFind { $0.startReplacing(with: $1) }
        case .findSelection: findSelection()
        case .findNext: workspace.sidebar.find.step(1)
        case .findPrevious: workspace.sidebar.find.step(-1)
        case .commandPalette: if workspace.isPaletteOpen { workspace.closePalette() } else { workspace.openPalette(host: HostLink(self)) }
        case .toggleRibbon: change { $0.ribbonOpen.toggle() }
        case .setLayout(let layout): change { $0.layout = layout }
        case .toggleSidebar: toggle(\.sidebar, isShown: state.panels.sidebar, .sidebar)
        case .showPane(let pane):
            change { ($0.sidebar, $0.favored) = (true, .sidebar) }
            workspace.layoutSubtreeIfNeeded()
            workspace.sidebar.open(pane)
            refreshNow()
        case .moveFocus(let way): if !workspace.moveFocus(way) { say("열려 있는 사이드바나 패널이 없습니다") }
        case .toggleInspector:
            toggle(\.inspector, isShown: state.panels.inspector, .inspector)
        case .toggleAssist: toggleAssistant()
        case .compareSaved: compareWithSaved()
        case .compareFile: chooseComparison()
        case .nextDifference(let way): peeker.go(way, .keys)
        case .endComparing: endComparing()
        case .stepTab(let way): window.map { Tabs.step(from: $0, by: way) }
        case .detachTab: window.map { if !Tabs.detach($0) { say("열려 있는 대화상자를 닫은 후 이동할 수 있습니다", isUrgent: true) } }
        case .mergeWindows: window.map(Tabs.merge)
        case .closeOtherTabs: window.map { own in Tabs.close(Tabs.all(with: own).filter { $0 !== own }) }
        case .closeWindow: window.map { Tabs.close(Tabs.all(with: $0)) }
        case .toggleRuler: change { $0.ruler.toggle() }
        case .toggleLineNumbers: change { $0.lineNumbers.toggle() }
        case .toggleMarks: change { $0.marks.toggle() }
        case .toggleBareLines: change { $0.bareLines.toggle() }
        case .toggleSpelling: preferences.spelling.toggle()
        case .zoomIn: workspace.zoomStep(1)
        case .zoomOut: workspace.zoomStep(-1)
        case .zoomActual: pageView.setZoom(1)
        case .zoomWidth: pageView.fit(.width)
        case .zoomPage: pageView.fit(.page)
        case .setSpread(let isOn):
            // 모든 쪽 보기에서 고르면 본문으로 돌아와 그 배치가 된다.
            change { $0.spread = isOn }
            leaveAllPages()
        case .togglePaged:
            // 모든 쪽 보기에서는 꺼져 보인다. 누르면 켜진다.
            change { $0.paged = $0.allPages ? false : !$0.paged }
            leaveAllPages()
        case .allPages: options.allPages ? leaveAllPages() : showAllPages()
        case .nextMisspelling: nextMisspelling()
        case .suggestSpelling: suggestSpelling()
        case .showMissingFonts: showMissingFonts()
        case .openLink: state.field.map(openLink)
        }
    }

    /// 좁아서 숨어 있던 판은 끄는 대신 다른 판을 밀어내고 보인다.
    private func toggle(_ key: WritableKeyPath<ViewOptions, Bool>, isShown: Bool, _ panel: ViewOptions.Panel) {
        change {
            $0[keyPath: key] = !isShown
            if !isShown { $0.favored = panel }
            // 닫았으면 남은 것은 두컴 AI다.
            if panel == .inspector { $0.latest = isShown ? .assist : .inspector }
        }
    }

    func change(_ edit: (inout ViewOptions) -> Void) {
        var own = options
        edit(&own)
        let width = workspace.bounds.width
        let (before, after) = (PanelRule.visible(options, width: width), PanelRule.visible(own, width: width))
        setOptions(own)
        // 열어 둔 오른쪽 판이 다른 것에 자리를 내주었으면, 왜 사라지고 언제 돌아오는지 창마다 한 번 말한다.
        guard yielding == nil, let gone = before.right.subtracting(after.right).first(where: { $0 == .assist ? own.assist : own.inspector }) else { return }
        var closed = own
        closed.sidebar = false
        let way = own.sidebar && PanelRule.holdsBoth(closed, width: width) ? "윈도우를 넓히거나 사이드바를 닫으면" : "윈도우를 넓히면"
        let told = "\(gone == .assist ? "두컴 AI를" : "속성 패널을") 잠시 접었습니다. \(way) 함께 보입니다"
        yielding = told
        say(told)
    }

    // MARK: 모든 쪽 보기

    /// 읽던 쪽이 골라진 채로 연다.
    private func showAllPages() {
        let shown = pageView.visibleRect
        reading = pageView.pagePoint(shown.origin)
        let page = pageView.pagePoint(CGPoint(x: shown.midX, y: shown.midY)).page
        change { $0.allPages = true }
        workspace.grid.reload()
        workspace.layoutSubtreeIfNeeded()
        workspace.grid.select(page, reveals: false)
        workspace.grid.center()
        refreshNow()
        returnToDocument()
    }

    /// 본문으로 돌아온다. `page`를 주면 그 쪽으로 가고, 아니면 보던 자리다. 찾은 곳처럼 곧 다른 데를 보일 것이면 `restoring`이 거짓이다.
    func leaveAllPages(to page: Int? = nil, restoring: Bool = true) {
        guard options.allPages else { return }
        // 찾기 칸에서 넘어왔으면 초점을 빼앗지 않는다.
        let hadFocus = window?.firstResponder === workspace.grid
        change { $0.allPages = false }
        workspace.layoutSubtreeIfNeeded()
        if hadFocus || restoring { returnToDocument() }
        if let page { go(toPage: page) } else if restoring, let reading { pageView.look(at: reading) }
        reading = nil
    }

    /// 고른 글이 있으면 그것을 찾을 말로 넣는다.
    private func openFind(_ start: (FindPane, String?) -> Void) {
        change { ($0.sidebar, $0.favored) = (true, .sidebar) }
        workspace.layoutSubtreeIfNeeded()
        workspace.sidebar.select(.find)
        let range = session.paragraphSelection
        let text = (session.paragraphText as NSString).substring(with: range)
        start(workspace.sidebar.find, text.count < 60 ? text : nil)
    }

    /// 고른 글을 찾을 말로 삼기만 한다. 화면은 그대로이고 ⌘G로 이어 찾는다. 다른 앱에서도 그 말로 찾을 수 있다.
    private func findSelection() {
        let text = (session.paragraphText as NSString).substring(with: session.paragraphSelection)
        guard !text.isEmpty else { return say("한 문단 안의 글을 선택하세요") }
        workspace.sidebar.find.use(text)
        say("“\(text.count > 20 ? text.prefix(20) + "…" : text)” · ⌘G로 이어 찾습니다")
    }

    /// F3: 커서를 옮기는 만큼 고른다. 이어서 누르면 낱말, 문단, 문서 전체로 넓어진다.
    private func extendSelection() {
        let presses = blockPresses + 1
        pageView.isExtending = true
        switch presses {
        case 1: say("블록: 커서를 이동하는 만큼 선택합니다(⎋로 끝내기)")
        case 2: pageView.selectWord()
        case 3: pageView.selectParagraph()
        default: session.selectAll()
        }
        if presses > 1 { pageView.refresh(scrollToCaret: false) }
        // 고른 것이 바뀌면 0으로 돌아가므로 마지막에 적는다.
        blockPresses = presses
    }

    private func selectLines(_ widen: (CellSpan, (rows: Int, columns: Int)) -> CellSpan) {
        guard let table = state.context.table, let span = state.context.cells.flatMap(CellSpan.init), let size = session.size(ofTable: table) else { return }
        do { try session.selectCells(widen(span, size).text, of: table) } catch { return say(error.localizedDescription, isUrgent: true) }
        pageView.refresh()
    }

    /// 커서가 있거나 고른 곳의 모양을 집는다. 섞인 값은 집지 않는다. 다른 창에서도 붙인다.
    private func copyFormat() {
        FormatBrush.picked = (state.char.params, state.para.params)
        say("모양을 복사했습니다. 적용할 곳을 선택하고 ‘모양 붙이기’를 누르세요")
    }

    private func pasteFormat() {
        guard let picked = FormatBrush.picked else { return say("먼저 ‘모양 복사’를 사용하세요") }
        run(EngineCall([.charFormat, .paraFormat]) { _ in [(.charFormat, ["set": picked.char]), (.paraFormat, ["set": picked.para])] }.named("모양 붙이기"))
    }

    /// 한컴의 ⌥C. 고른 것이 없으면 집고, 있으면 집어 둔 것을 입힌다.
    private func brushFormat() {
        if state.hasSelection, FormatBrush.picked != nil { return pasteFormat() }
        copyFormat()
        say("모양을 복사했습니다. 적용할 곳을 선택하고 다시 누르세요")
    }

    private func nextMisspelling() {
        say("맞춤법 검사 중…")
        pageView.spelling.next(in: pageView) { [weak self] in
            guard let self else { return }
            switch $0 {
            case .found(let own, let wrapped):
                self.go(to: own.from, own.to)
                self.say(wrapped ? "문서의 처음부터 다시 찾았습니다" : nil)
            case .none: self.say("맞춤법 오류가 없습니다")
            case .stopped: self.say(nil)
            }
        }
    }

    /// 고른 낱말 아래에 추천하는 말을 펼친다. 오른쪽 단추 메뉴의 맞춤법 부분과 같다.
    private func suggestSpelling() {
        guard let mistake = pageView.spelling.mistakeHere(in: pageView) else { return say("선택한 곳에 맞춤법 오류가 없습니다. ‘다음 맞춤법 오류’로 이동할 수 있습니다") }
        let menu = NSMenu()
        ContextMenu.addSpelling(mistake, to: menu, self)
        let place = pageView.viewRect(mistake.areas.first ?? session.caret)
        Self.popUp(menu, NSPoint(x: place.minX, y: place.maxY + 4), pageView)
    }

    /// 원래 글꼴과 대신 그리는 글꼴을 늘어놓는다. 고르면 그 글꼴로 쓴 첫 글로 간다.
    private func showMissingFonts() {
        let menu = NSMenu()
        func note(_ text: String) {
            let own = NSMenuItem(title: text, action: nil, keyEquivalent: "")
            own.isEnabled = false
            menu.addItem(own)
        }
        note("이 Mac에 없는 글꼴 → 대체 글꼴")
        for own in state.missingFonts {
            menu.addItem(ClosureItem("\(own.font) → \(state.substitute(for: own.font) ?? "")") { [weak self] in self?.go(to: own.from, own.to) })
        }
        menu.addItem(.separator())
        note("줄과 쪽은 원래 글꼴의 폭으로 나눕니다")
        note("원래 글꼴을 설치하면 해당 글꼴로 표시됩니다")
        let place = workspace.status.fontsPlace
        Self.popUp(menu, NSPoint(x: place.minX, y: place.minY - 4), workspace.status)
    }

    /// 시험은 메뉴를 펼치지 않고 이것을 바꾼다. 펼친 메뉴는 고를 때까지 돌아오지 않는다.
    static var popUp: (NSMenu, NSPoint, NSView) -> Void = { $0.popUp(positioning: $0.items.first, at: $1, in: $2) }

    // MARK: 붙이기 옵션

    func showPasteOptions() {
        let button = PasteOptionsButton { [weak self] look in
            guard let self else { return }
            // 방금 붙인 것을 되돌리고 다른 모양으로 다시 붙인다.
            self.session.undo()
            self.pageView.refresh(contentChanged: true)
            self.pageView.pasteAgain(look)
        }
        let caret = pageView.viewRect(session.caret)
        // 붙인 글의 끝이 창의 가장자리에 있어도 단추는 보이는 곳에 있다.
        let room = pageView.visibleRect.insetBy(dx: 6, dy: 6)
        button.setFrameOrigin(NSPoint(x: max(room.minX, min(caret.maxX + 6, room.maxX - button.frame.width)), y: max(room.minY, min(caret.maxY + 4, room.maxY - button.frame.height))))
        pageView.addSubview(button)
    }

    /// 떠 있었으면 참을 준다.
    @discardableResult
    func hidePasteOptions() -> Bool {
        let own = pageView.subviews.filter { $0 is PasteOptionsButton }
        own.forEach { $0.removeFromSuperview() }
        return !own.isEmpty
    }

    // MARK: 내보내기와 인쇄

    /// 내보낼 파일의 이름. 확장자는 뺀다.
    ///
    /// 창의 제목은 Finder가 확장자를 숨긴 파일이면 이미 확장자가 없다. 거기서 한 번 더 떼면 "보고서_v1.2"가 "보고서_v1"이 된다. 저장한 적 없는 문서의 이름에도 뗄 확장자가 없다.
    var exportName: String {
        guard let file = (document as? NSDocument)?.fileURL else { return (document as? NSDocument)?.displayName ?? window?.title ?? "문서" }
        // 확장자 없이 받은 한글 문서도 열린다. 우리가 아는 확장자만 뗀다. 디스크 이름의 `:`은 화면에서 `/`다.
        let isKnown = ["hwp", "hwpx"].contains(file.pathExtension.lowercased())
        return (isKnown ? file.deletingPathExtension() : file).lastPathComponent.replacing(":", with: "/")
    }

    /// 암호가 걸렸거나 걸릴 문서를 내보내기 전에 할 말. 다 쓴 뒤에 말하면 암호 없는 파일이 이미 있다.
    var lockWarning: String? { session.summary?.protection == "password" ? "이 형식에는 암호가 걸리지 않습니다. 만든 파일은 암호 없이 열립니다." : nil }

    /// `kind`는 만들 파일의 확장자다.
    private func export(_ kind: String) {
        guard let window else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [UTType(filenameExtension: kind)].compactMap { $0 }
        panel.nameFieldStringValue = "\(exportName).\(kind)"
        panel.message = lockWarning ?? ""
        panel.beginSheetModal(for: window) { [weak self] answer in
            if answer == .OK, let url = panel.url { self?.export(kind, to: url) }
        }
    }

    func export(_ kind: String, to url: URL) {
        let isLocked = session.summary?.protection == "password"
        do {
            if kind == "pdf" {
                guard session.summary?.protection != "distribution" else { return say("배포용 문서는 PDF로 내보낼 수 없습니다", isUrgent: true) }
                let pages = session.printed()
                return makeFiles(.pdf(url.lastPathComponent, note: isLocked ? ". 이 파일에는 암호가 걸리지 않습니다" : ""), at: url) { goesOn in
                    try pages.exportPDF(to: url, goesOn: goesOn)
                    return 1
                }
            }
            let markdown = kind == "md"
            if case .wouldLose(let reason) = try session.exportText(to: url, markdown: markdown) {
                guard HancomDocument.askLoss(.init(title: "텍스트로 내보내면 일부 내용이 유실됩니다", detail: Wording.forPeople(reason), confirm: "그래도 내보내기")) == .accept else { return }
                _ = try session.exportText(to: url, markdown: markdown, allowingLoss: true)
            }
            say("“\(url.lastPathComponent)”로 내보냈습니다" + (isLocked ? ". 이 파일에는 암호가 걸리지 않습니다" : ""))
        } catch { say(error.localizedDescription, isUrgent: true) }
    }

    private func exportPNG() {
        guard let window else { return }
        guard session.summary?.protection != "distribution" else { return say("배포용 문서는 그림으로 내보낼 수 없습니다", isUrgent: true) }
        let export = ImageExport(session: session, name: exportName, warning: lockWarning)
        let panel = export.panel
        panel.beginSheetModal(for: window) { [weak self] answer in
            guard answer == .OK, let folder = panel.url else { return }
            guard let self else { return }
            let isLocked = self.session.summary?.protection == "password"
            do { self.makeFiles(.png(note: isLocked ? ". 그림에는 암호가 걸리지 않습니다" : ""), at: folder, try export.work(to: folder)) } catch { self.say(error.localizedDescription, isUrgent: true) }
        }
    }

    /// 파일을 만드는 일에 쓰는 말들
    struct Making {
        /// 진행: "PDF로 내보내는 중"
        let doing: String
        /// 세는 말: "쪽"
        let unit: String
        let stopped: String
        let made: @MainActor (_ count: Int) -> String
        /// 다 만든 뒤에만 덧붙이는 말
        let note: @MainActor () -> String

        static func pdf(_ name: String, note: String) -> Making { Making(doing: "PDF로 내보내는 중", unit: "쪽", stopped: "내보내기를 중단했습니다", made: { _ in "“\(name)”로 내보냈습니다" }, note: { note }) }
        static func png(note: String) -> Making { Making(doing: "PNG로 내보내는 중", unit: "쪽", stopped: "내보내기를 중단했습니다", made: { "PNG 파일 \($0)개를 생성했습니다" }, note: { note }) }
        static func pictures(note: @escaping @MainActor () -> String) -> Making { Making(doing: "그림을 저장하는 중", unit: "개", stopped: "그림 저장을 중단했습니다", made: { "그림 파일 \($0)개를 저장했습니다" }, note: note) }
    }

    /// PDF와 그림들을 뒤에서 만든다. 상태줄에 진행과 '멈추기'가 있고, 끝나거나 멈추면 만든 것을 Finder에서 볼 수 있다. `place`는 만든 파일이나 그 폴더다.
    func makeFiles(_ making: Making, at place: URL, _ work: @escaping @Sendable (_ goesOn: @escaping (Int, Int) -> Bool) throws -> Int) {
        guard exporting == nil else { return say("진행 중인 내보내기가 끝난 후 다시 시도하세요", isUrgent: true) }
        let job = ExportJob()
        exporting = job
        let owner = document as? HancomDocument
        // 만드는 동안 창을 닫거나 되돌려 새 창이 될 수 있다. 말할 창은 그때그때 찾는다.
        let window = { [weak self, weak owner] () -> DocumentWindowController? in
            guard let owner else { return self?.document == nil && self?.window?.contentView != nil ? self : nil }
            return owner.windowControllers.last as? DocumentWindowController
        }
        let stop: StatusBarView.Act = ("중단", { [weak job] in job?.stop() })
        workspace.status.say(making.doing, act: stop, stays: true, fraction: 0)
        job.onProgress = { done, count in
            guard let own = window(), own.exporting === job else { return }
            own.workspace.status.say("\(making.doing): \(done)/\(count)\(making.unit)", act: stop, stays: true, isQuiet: true, fraction: Double(done) / Double(max(count, 1)))
        }
        job.run(work) { [weak self, weak owner] end in
            if let owner { owner.exporting = nil } else { self?.exporting = nil }
            let status = window()?.workspace.status
            let reveal: StatusBarView.Act = ("Finder에서 보기", { StartView.reveal(place) })
            switch end {
            case .done(let count): status?.say(making.made(count) + making.note(), act: reveal)
            case .stopped(let count): status?.say("\(making.stopped). " + (count == 0 ? "생성된 파일이 없습니다" : making.made(count)), act: count == 0 ? nil : reveal)
            case .failed(let reason, let count):
                let told = (count == 0 ? "" : "\(count)개를 생성한 후 중단했습니다: ") + reason
                // 창이 없으면 상태줄도 없다. 만든 줄 알고 보내러 갈 파일이 없다는 것은 꼭 알아야 한다.
                if let status { status.say(told, isUrgent: true, act: count == 0 ? nil : reveal) } else { HancomDocument.warn("“\(place.lastPathComponent)”로 내보낼 수 없습니다", told) }
            }
        }
    }

    private func printDocument() {
        guard let window else { return }
        guard session.summary?.protection != "distribution" else { return say("배포용 문서는 인쇄할 수 없습니다", isUrgent: true) }
        PrintView.operation(for: session, title: window.title).runModal(for: window, delegate: nil, didRun: nil, contextInfo: nil)
    }
}

/// 붙인 글 옆에 잠깐 뜨는 단추
@MainActor
final class PasteOptionsButton: Surface {
    let choose: (ClipboardBridge.Look) -> Void
    private var button: ToolButton?

    init(choose: @escaping (ClipboardBridge.Look) -> Void) {
        self.choose = choose
        super.init(Palette.panel)
        let own = ToolButton("붙이기 옵션", icon: .symbol("doc.on.clipboard")) { [weak self] in self?.open($0) }
        own.opensMenu = true
        own.toolTip = "붙이기 옵션"
        setFrameSize(own.frame.size)
        addSubview(own)
        button = own
        wantsLayer = true
        layer?.cornerRadius = Radius.control
        layer?.borderWidth = 1
        layer?.borderColor = NSColor.black.withAlphaComponent(0.18).cgColor
    }

    private func open(_ button: NSView) {
        let menu = NSMenu()
        for look in ClipboardBridge.Look.allCases {
            let item = NSMenuItem(title: look.title, action: #selector(pick(_:)), keyEquivalent: "")
            (item.target, item.representedObject) = (self, look.rawValue)
            menu.addItem(item)
        }
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: button.bounds.maxY + 4), in: button)
    }

    @objc private func pick(_ item: NSMenuItem) { (item.representedObject as? String).flatMap(ClipboardBridge.Look.init).map(choose) }
}

/// 복사한 모양. 앱에 하나라 어느 창에서나 붙인다. 붙인 뒤에도 남아 여러 곳에 이어 입힌다.
@MainActor
enum FormatBrush { static var picked: (char: JSONValue, para: JSONValue)? }
