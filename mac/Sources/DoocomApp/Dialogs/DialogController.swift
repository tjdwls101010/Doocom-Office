import AppKit
import DesignSystem
import DoocomKit

/// 대화상자를 창에 붙은 판으로 띄우고, 확인하면 명령을 부른다.
@MainActor
final class DialogController {
    private unowned let owner: DocumentWindowController
    private let panel: NSPanel
    let view: DialogView

    init(_ spec: DialogSpec, _ model: FormModel, for owner: DocumentWindowController) {
        self.owner = owner
        view = DialogView(spec, model: model, fonts: owner.fonts)
        panel = NSPanel(contentRect: view.frame, styleMask: [.titled, .docModalWindow], backing: .buffered, defer: true)
        panel.title = spec.title
        panel.contentView = view
        panel.initialFirstResponder = view.firstStop
        panel.autorecalculatesKeyViewLoop = false
        view.onCancel = { [weak self] in self?.close() }
        view.onConfirm = { [weak self] in self?.confirm() }
        view.onExtra = { [weak self] index in
            guard let self else { return }
            self.keepingFocus {
                guard self.takesTyped() else { return }
                self.attempt { self.end(try spec.extras[index].act(self.view.model, owner)) }
            }
        }
    }

    func open() {
        // 만든 뒤에 다른 장을 골랐을 수 있다. 가려진 장의 칸에는 초점을 둘 수 없다.
        panel.initialFirstResponder = view.firstStop
        owner.window?.beginSheet(panel)
    }

    func close() {
        owner.window?.endSheet(panel)
        owner.dialog = nil
        owner.window?.makeFirstResponder(owner.pageView)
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
        guard dialog == nil else { return }
        refreshNow()
        // 링크 안에서 또 링크를 걸거나 누름틀 안에 누름틀을 넣을 수는 없다. 있는 것을 고친다.
        let id = switch (id, state.field?.kind) {
        case (.hyperlink, "hyperlink"): DialogID.editHyperlink
        case (.clickHere, "click_here"): DialogID.editClickHere
        default: id
        }
        let spec = Dialogs.spec(id, state, session)
        let own = DialogController(spec, model(for: spec, id), for: self)
        // 지금 쓰는 목록의 탭으로 연다.
        if id == .numbering { own.view.select(Dialogs.listTab(own.view.model)) }
        if id == .headerFooter, pageView.repeatedKind == .footer { own.view.select(1) }
        dialog = own
        own.open()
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
                if given == nil, command == .tableResizeColumns, let width = evenColumnWidth { model.scope(source).show("width", width) }
                // 새로 놓는 쪽 번호는 한글처럼 양옆에 줄표를 넣는다.
                if command == .pageNumber, model.scope(source)["place"] == "none" { model.scope(source).show("dash", true) }
                // 단이 하나면 간격이 없다. 단을 늘리면 엔진이 이 간격을 쓴다.
                if command == .columnFormat, model.scope(source).number("set.count", 1) == 1 { model.scope(source).show("set.gap", "8mm") }
            case .local: if id == .information { model.fill(.local, Properties(.object(Dialogs.facts(session)))) }
            }
        }
        return model
    }

    /// 고른 칸들의 너비가 0.05pt 안에서 같으면 그 너비
    private var evenColumnWidth: JSONValue? {
        guard let span = state.context.cells.flatMap(CellSpan.init), let table = session.geometry(ofPage: session.caret.page)?.tables.first(where: { $0.table == state.context.table }) else { return nil }
        let edges = table.columns.filter { (span.columns.lowerBound - 1...span.columns.upperBound).contains($0.number) }.map(\.at)
        let widths = zip(edges.dropFirst(), edges).map { $0 - $1 }
        guard let least = widths.min(), let most = widths.max(), most - least < 0.05 else { return nil }
        return .points(least)
    }
}
