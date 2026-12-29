import AppKit
import DesignSystem
import DoocomKit

/// 대화상자를 띄우고, 확인하면 명령을 부른다. 창에 붙은 판이 보통이고, 모양 창은 본문 옆에 떠서 고르는 대로 보인다.
@MainActor
final class DialogController {
    private unowned let owner: DocumentWindowController
    private let panel: NSPanel
    private let trial: LiveTrial?
    /// 우리가 놓은 자리. 문서 창의 왼쪽 위에서 잰다: 문서 창을 옮기면 판도 따라간다.
    private var placed: CGPoint?
    let view: DialogView

    init(_ spec: DialogSpec, _ model: FormModel, for owner: DocumentWindowController) {
        self.owner = owner
        trial = spec.isLive ? LiveTrial(spec, model, for: owner) : nil
        model.isLive = trial != nil
        view = DialogView(spec, model: model, fonts: owner.fonts)
        if trial != nil || spec.floats {
            let own = LivePanel(view, title: spec.title)
            own.page = owner.pageView
            panel = own
        } else {
            panel = NSPanel(contentRect: view.frame, styleMask: [.titled, .docModalWindow], backing: .buffered, defer: true)
            panel.title = spec.title
            panel.contentView = view
        }
        panel.initialFirstResponder = view.firstStop
        panel.autorecalculatesKeyViewLoop = false
        if spec.floats { (panel as? LivePanel)?.onClose = { [weak self] in self?.close() } }
        view.onCancel = { [weak self] in self?.close() }
        view.onConfirm = { [weak self] in self?.confirm() }
        view.onExtra = { [weak self] index in
            guard let self else { return }
            self.keepingFocus {
                guard self.takesTyped() else { return }
                self.attempt { self.end(try spec.extras[index].act(self.view.model, owner)) }
            }
        }
        model.press = { [weak self] in
            switch $0 {
            case .confirm: self?.confirm()
            case .extra(let index): self?.view.onExtra(index)
            }
        }
        if let trial { model.watch { [weak trial] in trial?.changed() } }
    }

    /// 고르는 값을 본문에 입혀 보이는가. 받거나 그만둘 때까지 다른 편집을 막는다.
    var isLive: Bool { trial != nil }
    /// 본문 옆에 떠 있는가. 아니면 창에 붙어 본문을 가린다.
    var isFloating: Bool { panel is LivePanel }
    var floating: LivePanel? { panel as? LivePanel }
    var title: String { view.spec.title }
    fileprivate(set) var id: DialogID?

    func open() {
        // 만든 뒤에 다른 장을 골랐을 수 있다. 가려진 장의 칸에는 초점을 둘 수 없다.
        panel.initialFirstResponder = view.firstStop
        guard let window = owner.window else { return }
        guard isFloating else {
            window.beginSheet(panel)
            return
        }
        owner.pageView.outlinesSelection = isLive
        // 시험의 창은 화면에 없다.
        guard window.isVisible else { return }
        let screens = ([window.screen ?? NSScreen.main].compactMap { $0 } + NSScreen.screens).map(\.visibleFrame)
        let remembered = owner.preferences.livePanelOffset.map { CGPoint(x: window.frame.minX + $0.x, y: window.frame.maxY + $0.y - panel.frame.height) }
        panel.setFrameOrigin(LivePanel.place(panel.frame.size, beside: owner.pageView.workOnScreen, on: screens, remembered: remembered))
        placed = offset(from: window)
        window.addChildWindow(panel, ordered: .above)
        panel.makeKeyAndOrderFront(nil)
    }

    /// 문서 창의 왼쪽 위에서 판의 왼쪽 위까지. 까닭을 보이느라 아래로 커져도 그대로다.
    private func offset(from window: NSWindow) -> CGPoint { CGPoint(x: panel.frame.minX - window.frame.minX, y: panel.frame.maxY - window.frame.maxY) }

    func close() { close(accepting: false) }

    private func close(accepting: Bool) {
        // 끝낸 뒤에 화면을 고쳐야 도구들이 다시 켜진다.
        owner.dialog = nil
        if isFloating {
            owner.pageView.outlinesSelection = false
            trial?.end(accepting: accepting)
            // 취소는 문서가 바뀐 것으로 알리지 않는다. 입혀 보는 동안 세지 못한 것을 센다.
            owner.looks?.view.documentChanged()
            // 치던 칸을 놓아 준다. 쉬면 보내려던 수가 남아 있으면 닫은 뒤에 울린다.
            panel.makeFirstResponder(nil)
            if let window = owner.window, panel.parent != nil, let placed, case let now = offset(from: window), abs(now.x - placed.x) + abs(now.y - placed.y) > 2 { owner.preferences.livePanelOffset = now }
            owner.window?.removeChildWindow(panel)
            panel.orderOut(nil)
            // 곧바로 부르는 기능이 아직 모양 창이 떠 있다고 보지 않게 한다.
            owner.refreshNow()
        } else { owner.window?.endSheet(panel) }
        owner.returnToDocument()
    }

    /// 창을 앞으로 가져와 까닭을 말한다.
    func comeForward(saying reason: String? = nil, isRefusal: Bool = true) {
        if isRefusal { NSSound.beep() }
        if panel.parent != nil { panel.makeKeyAndOrderFront(nil) }
        reason.map(view.model.tell)
    }

    private func end(_ ending: DialogSpec.Ending) {
        switch ending {
        case .closes: close()
        case .stays(let said): view.model.note(said)
        }
    }

    /// 값을 받느라 거둔 초점을, 대화상자가 남아 있으면 있던 칸에 돌려준다.
    private func keepingFocus(_ work: () -> Void) {
        let now = panel.firstResponder
        // 글을 치는 칸의 초점은 창이 함께 쓰는 편집기에 있다.
        let own = (now as? NSTextView)?.delegate as? NSView ?? now as? NSView
        work()
        if owner.dialog === self, let own, own.window === panel, !own.isHiddenOrHasHiddenAncestor { panel.makeFirstResponder(own) }
    }

    private func attempt(_ work: () throws -> Void) {
        do { try work() } catch {
            NSSound.beep()
            view.model.tell(error.localizedDescription)
        }
    }

    /// 아직 끝내지 않은 칸의 값까지 받는다. 받을 수 없는 값이면 까닭을 보이고 거짓을 준다.
    private func takesTyped() -> Bool {
        view.model.tell(nil)
        panel.makeFirstResponder(nil)
        return view.model.problem == nil
    }

    func confirm() { keepingFocus(accept) }

    private func accept() {
        guard takesTyped() else { return }
        let (spec, model) = (view.spec, view.model)
        attempt {
            var said: String?
            if let trial {
                try trial.show()
                return close(accepting: true)
            }
            if let act = spec.act { try act(model, owner) } else {
                let steps = try spec.steps?(model) ?? model.steps
                // 손댄 것이 없으면 문서도 그대로다.
                if !steps.isEmpty { said = try owner.runThrowing(EngineCall(steps.map(\.0)) { _ in steps }.named(spec.title)) }
            }
            end(spec.staysOpen ? .stays(said) : .closes)
        }
    }
}

extension DocumentWindowController {
    func present(_ id: DialogID) {
        // 본문 옆에 떠 있는 것은 다른 창을 막지 않는다. 같은 것을 또 부르면 앞으로 가져온다.
        if let dialog, dialog.isFloating, !dialog.isLive {
            if dialog.id == id { return dialog.comeForward(isRefusal: false) }
            dialog.close()
        }
        guard dialog == nil else { return }
        refreshNow()
        // 링크 안에서 또 링크를 걸거나 누름틀 안에 누름틀을 넣을 수는 없다. 있는 것을 고친다.
        let id = switch (id, state.field?.kind) {
        case (.hyperlink, "hyperlink"): DialogID.editHyperlink
        case (.clickHere, "click_here"): DialogID.editClickHere
        default: id
        }
        var spec = Dialogs.spec(id, state, session)
        if id == .charShape, state.context.selected.kind == .caret { spec.hint = "선택한 글이 없어, 이어서 입력하는 글에 적용됩니다." }
        let own = DialogController(spec, model(for: spec, id), for: self)
        own.id = id
        // 지금 쓰는 목록의 탭으로 연다.
        if id == .numbering { own.view.select(Dialogs.listTab(own.view.model)) }
        if id == .headerFooter, pageView.repeatedKind == .footer { own.view.select(1) }
        dialog = own
        own.open()
        // 본문의 기능이 꺼진 것을 도구들이 보인다.
        if own.isLive { refreshNow() }
    }

    /// 칸들이 쓰는 명령마다 지금 값을 물어 채운다. 하나로 답할 수 없는 곳이면 자리만 채운 빈 값에서 시작한다.
    private func model(for spec: DialogSpec, _ id: DialogID) -> FormModel {
        let model = FormModel(state: state, fonts: fonts)
        // 셀의 선은 명령의 인자가 아니라 덧붙은 답에 있어, 칸이 직접 가리키지 않는다.
        for source in spec.sources.union(id == .cellBorder ? [.engine(.cellBorder)] : []) {
            switch source {
            case .footnotes, .endnotes: (try? session.noteProperties(source == .footnotes ? "footnote" : "endnote")).map { model.fill(source, $0) }
            case .engine(let command):
                let given = try? session.properties(of: command.rawValue)
                model.fill(source, given ?? Properties(.object(command.place(state))))
                // 필드의 글은 물음이 따로 답한다. 처음 값으로 두면 고쳤을 때만 보낸다.
                if command == .fieldFill, let field = state.field { model.fill(source, Properties(.object(command.place(state).merging(["text": .string(field.text)]) { own, _ in own }))) }
                // 같게 나눈 칸도 반올림 때문에 너비가 조금씩 달라, 엔진은 하나로 답하지 않는다.
                if given == nil, command == .tableResizeColumns, let width = DocumentState.evenColumnWidth(session, state.context) { model.scope(source).show("width", width) }
                // 새로 놓는 쪽 번호는 한글처럼 양옆에 줄표를 넣는다.
                if command == .pageNumber, model.scope(source)["place"] == "none" { model.scope(source).show("dash", true) }
                // 단이 하나면 간격이 없다. 단을 늘리면 엔진이 이 간격을 쓴다.
                if command == .columnFormat, model.scope(source).number("set.count", 1) == 1 { model.scope(source).show("set.gap", "8mm") }
            case .local:
                if id == .information { model.fill(.local, Properties(.object(Dialogs.facts(session)))) }
                // 사이드바에서 쓰던 말을 이어 쓴다.
                if id == .replace { model.fill(.local, Properties(["find": workspace.sidebar.find.query.json, "replace": .string(workspace.sidebar.find.replacementBox.text)])) }
            }
        }
        return model
    }
}
