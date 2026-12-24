import AppKit
import DesignSystem
import DoocomKit

/// 대화상자를 창에 붙은 판으로 띄우고, 확인하면 명령을 부른다.
@MainActor
final class DialogController {
    private unowned let owner: DocumentWindowController
    private let panel: NSPanel
    let view: DialogView

    init(_ spec: DialogSpec, values: [EngineName: Properties], for owner: DocumentWindowController) {
        self.owner = owner
        view = DialogView(spec, model: FormModel(state: owner.state, values: values), fonts: owner.fonts)
        panel = NSPanel(contentRect: view.frame, styleMask: [.titled, .docModalWindow], backing: .buffered, defer: true)
        panel.title = spec.title
        panel.contentView = view
        panel.initialFirstResponder = view.firstStop
        panel.autorecalculatesKeyViewLoop = false
        view.onCancel = { [weak self] in self?.close() }
        view.onConfirm = { [weak self] in self?.confirm() }
        view.onExtra = { [weak self] index in
            guard let self else { return }
            self.attempt { if try spec.extras[index].act(self.view.model, owner) { self.close() } }
        }
    }

    func open() { owner.window?.beginSheet(panel) }

    func close() {
        owner.window?.endSheet(panel)
        owner.dialog = nil
        owner.window?.makeFirstResponder(owner.pageView)
    }

    private func attempt(_ work: () throws -> Void) {
        do { try work() } catch {
            NSSound.beep()
            view.explain(error.localizedDescription)
        }
    }

    func confirm() {
        // 아직 끝내지 않은 칸의 값까지 받는다.
        panel.makeFirstResponder(nil)
        attempt {
            switch view.spec.submit {
            case .engine(let target): try send(view.model.calls, on: target)
            case .custom(let submit): try submit(view.model, owner)
            }
            close()
        }
    }

    /// 여러 명령을 부르는 대화상자에서 뒤의 것이 실패하면 앞의 것도 되돌린다. 반만 바뀐 문서를 남기지 않는다.
    private func send(_ calls: [(EngineName, [String: JSONValue])], on target: Target) throws {
        for (index, call) in calls.enumerated() {
            do { try owner.runThrowing(EngineCall(call.0, on: target, with: call.1)) } catch {
                for _ in 0..<index { owner.session.undo() }
                owner.pageView.refresh(contentChanged: true)
                throw error
            }
        }
    }
}

extension DocumentWindowController {
    func present(_ id: DialogID) {
        guard dialog == nil else { return }
        let spec = Dialogs.spec(id, state)
        var values: [EngineName: Properties] = [:]
        for command in Set(spec.tabs.map(\.command)) { values[command] = session.properties(of: command.rawValue) }
        // 통계는 명령의 속성이 아니라 문서의 요약에서 온다.
        if id == .information, let summary = session.summary {
            let facts: [String: JSONValue] = [
                "format": .string(summary.format), "protection": summary.protection.map(JSONValue.string) ?? .null, "paragraphs": .number(Double(summary.paragraphs)),
                "sections": .number(Double(summary.sections)), "objects": .object(summary.objects.mapValues { .number(Double($0)) }),
            ]
            values[.information, default: Properties()].values.merge(facts) { $1 }
        }
        let own = DialogController(spec, values: values, for: self)
        dialog = own
        own.open()
    }
}
