import AppKit
import DesignSystem
import DoocomKit

/// 창이 스스로 하는 일들
extension DocumentWindowController {
    func act(_ action: ScreenAction) {
        switch action {
        case .newDocument, .closeStart, .settings, .about, .shortcutHelp, .website: NSApplication.shared.actions?.act(action)
        case .print: printDocument()
        case .exportPDF: exportPDF()
        case .extendSelection:
            pageView.isExtending.toggle()
            say(pageView.isExtending ? "블록: 커서를 옮기는 만큼 고릅니다(⎋로 끝내기)" : nil)
        case .copyFormat: copyFormat()
        case .find: openFind()
        case .findNext: workspace.sidebar.find.step(1)
        case .findPrevious: workspace.sidebar.find.step(-1)
        case .commandPalette: if workspace.isPaletteOpen { workspace.closePalette() } else { workspace.openPalette(host: self) }
        case .toggleRibbon: change { $0.ribbonOpen.toggle() }
        case .setLayout(let layout):
            change {
                $0.layout = layout
                // 간결 구성에는 리본이 없으니 서식을 바꿀 곳을 함께 연다.
                if layout == .compact { $0.inspector = true }
            }
        case .toggleSidebar: toggle(\.sidebar, isShown: state.panels.sidebar, .sidebar)
        case .toggleInspector: toggle(\.inspector, isShown: state.panels.inspector, .inspector)
        case .toggleRuler: change { $0.ruler.toggle() }
        case .toggleSpelling: change { $0.spelling.toggle() }
        case .zoomIn: pageView.zoomStep(1)
        case .zoomOut: pageView.zoomStep(-1)
        case .zoomActual: pageView.setZoom(1)
        case .zoomWidth: pageView.setZoom(pageView.fittingZoom(wholePage: false))
        case .zoomPage: pageView.setZoom(pageView.fittingZoom(wholePage: true))
        case .nextMisspelling: nextMisspelling()
        }
    }

    /// 좁아서 숨어 있던 판은 끄는 대신 다른 판을 밀어내고 보인다.
    private func toggle(_ key: WritableKeyPath<ViewOptions, Bool>, isShown: Bool, _ panel: ViewOptions.Panel) {
        change {
            $0[keyPath: key] = !isShown
            if !isShown { $0.favored = panel }
        }
    }

    private func change(_ edit: (inout ViewOptions) -> Void) {
        var own = options
        edit(&own)
        setOptions(own)
    }

    /// 고른 글이 있으면 그것을 찾을 말로 넣는다.
    private func openFind() {
        change { ($0.sidebar, $0.favored) = (true, .sidebar) }
        workspace.layoutSubtreeIfNeeded()
        workspace.sidebar.select(.find)
        let range = session.paragraphSelection
        let text = (session.paragraphText as NSString).substring(with: range)
        workspace.sidebar.find.start(with: text.count < 60 ? text : nil)
    }

    /// 고른 것이 없으면 커서가 있는 곳의 모양을 집고, 있으면 집어 둔 모양을 입힌다.
    private func copyFormat() {
        guard let char = state.char, let para = state.para else { return }
        guard state.hasSelection, let picked = pickedFormat else {
            pickedFormat = (char, para)
            return say("모양을 복사했습니다. 입힐 곳을 고르고 다시 누르세요")
        }
        run(EngineCall(.charShape) { _ in picked.char.values.filter { $0.value != .null } })
        run(EngineCall(.paraShape) { _ in picked.para.values.filter { $0.value != .null } })
    }

    private func nextMisspelling() {
        pageView.spelling.check(in: pageView)
        let here = pageView.viewRect(session.caret)
        let places = pageView.spelling.mistakes.compactMap { mistake in mistake.areas.first.map { (mistake, pageView.viewRect($0)) } }
        let next = places.first { $0.1.minY > here.minY + 1 || (abs($0.1.minY - here.minY) <= 1 && $0.1.minX > here.minX) } ?? places.first
        guard let next else { return say("보이는 쪽에서 맞춤법 오류를 찾지 못했습니다") }
        go(to: next.0.from, next.0.to)
    }

    // MARK: 붙이기 옵션

    func showPasteOptions() {
        let button = PasteOptionsButton { [weak self] look in
            guard let self else { return }
            // 방금 붙인 것을 되돌리고 다른 모양으로 다시 붙인다.
            self.session.undo()
            self.pageView.refresh(contentChanged: true)
            self.pageView.paste(look)
        }
        let caret = pageView.viewRect(session.caret)
        button.setFrameOrigin(NSPoint(x: caret.maxX + 6, y: caret.maxY + 4))
        pageView.addSubview(button)
    }

    func hidePasteOptions() { pageView.subviews.forEach { if $0 is PasteOptionsButton { $0.removeFromSuperview() } } }

    // MARK: 내보내기와 인쇄

    private func exportPDF() {
        guard let window else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.pdf]
        panel.nameFieldStringValue = (window.title as NSString).deletingPathExtension
        panel.beginSheetModal(for: window) { [weak self] answer in
            guard let self, answer == .OK, let url = panel.url else { return }
            do {
                try self.session.exportPDF(to: url)
                let isLocked = self.session.summary?.protection == "password"
                self.say(isLocked ? "PDF로 내보냈습니다. PDF에는 암호가 걸리지 않습니다" : "PDF로 내보냈습니다")
            } catch { self.say(error.localizedDescription, isUrgent: true) }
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
    private let choose: (ClipboardBridge.Look) -> Void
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
