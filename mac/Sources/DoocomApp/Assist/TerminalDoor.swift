import AppKit
import DoocomKit

/// 터미널의 `doocom … --open`이 열린 문서에 닿는 문. 사람이 설정에서 켰을 때만 열려 있다. 어느 창인지 찾고, 읽어도 되는 문서인지 보고, 고친 것은 사람이 쉬는 때에 넣는다.
@MainActor
final class TerminalDoor {
    /// 열린 문서의 창들. 시험은 이것을 바꾼다.
    static var windows: () -> [DocumentWindowController] = { NSDocumentController.shared.documents.flatMap(\.windowControllers).compactMap { $0 as? DocumentWindowController } }

    private var door: AssistDoor?
    /// 넣기를 기다리는 것과 그 창
    private var waiting: [UInt64: DocumentWindowController] = [:]
    private var timer: Timer?

    init(folder: URL) throws { door = try AssistDoor(folder: folder) { [weak self] in self?.hear($0) } }

    func close() {
        timer?.invalidate()
        (door, timer, waiting) = (nil, nil, [:])
    }

    private func hear(_ knock: AssistDoor.Knock) {
        guard let door else { return }
        switch knock.wants {
        case .list: door.list(knock.id, Self.windows().map(Self.told))
        case .read:
            guard let window = find(knock) else { return }
            door.give(knock.id, window: Self.mark(window), name: window.documentName, window.session)
        case .edit:
            guard let window = find(knock) else { return }
            guard mayEdit(knock.id, window) else { return }
            waiting[knock.id] = window
            door.edit(knock.id, window: Self.mark(window))
        case .put: put()
        case .over: waiting[knock.id] = nil
        }
    }

    private static func mark(_ window: DocumentWindowController) -> String { "\(ObjectIdentifier(window).hashValue)" }

    private static func told(_ window: DocumentWindowController) -> JSONValue {
        [
            "name": .string(window.documentName), "path": window.documentFile.map { .string($0.path) } ?? .null, "unsaved": .bool((window.document as? NSDocument)?.isDocumentEdited ?? true),
            "protection": window.session.summary?.protection.map(JSONValue.string) ?? .null,
        ]
    }

    /// 부른 이름의 창. 없거나 읽게 할 수 없으면 까닭을 말하고 `nil`을 준다.
    private func find(_ knock: AssistDoor.Knock) -> DocumentWindowController? {
        let all = Self.windows()
        var found = knock.name.map { name in all.filter { $0.documentFile?.path == name || $0.documentName.precomposedStringWithCanonicalMapping == name.precomposedStringWithCanonicalMapping } } ?? all
        // 사람은 문서를 확장자 없이 부르고, AI는 그 말을 그대로 적는다. 온전한 이름이 있으면 그것이 먼저다.
        if found.isEmpty, let name = knock.name { found = all.filter { ($0.documentName as NSString).deletingPathExtension.precomposedStringWithCanonicalMapping == name.precomposedStringWithCanonicalMapping } }
        let names = all.map(\.documentName).joined(separator: ", ")
        guard let window = found.first else {
            door?.refuse(knock.id, isWrong: true, all.isEmpty ? "두컴오피스에 열려 있는 문서가 없다" : "그런 문서는 열려 있지 않다. 열린 문서: \(names)")
            return nil
        }
        guard found.count == 1 else {
            door?.refuse(knock.id, isWrong: true, knock.name == nil ? "열린 문서가 여럿이다. 이름을 적는다: \(names)" : "이름이 같은 문서가 여럿이다. 경로로 적는다: \(found.map { $0.documentFile?.path ?? "저장하지 않은 문서" }.joined(separator: ", "))")
            return nil
        }
        return isOpen(knock.id, window) ? window : nil
    }

    /// 암호 문서는 사람이 그 창에서 허락해야 한다.
    private func isOpen(_ id: UInt64, _ window: DocumentWindowController) -> Bool {
        guard window.isLocked, window.assistant?.isOpenToTerminal != true else { return true }
        window.askForTerminal()
        door?.refuse(id, "암호가 걸린 문서다. 사람이 그 창의 두컴 AI에서 허락하면 다시 부른다")
        return false
    }

    private func mayEdit(_ id: UInt64, _ window: DocumentWindowController) -> Bool {
        guard isOpen(id, window) else { return false }
        guard window.assistant?.isWorking != true else {
            door?.refuse(id, "그 창에서 두컴 AI가 요청을 처리하고 있다. 끝난 뒤에 다시 한다")
            return false
        }
        return true
    }

    /// 사람이 쉬는 창에 넣는다. 쉬지 않으면 조금 뒤에 다시 본다.
    private func put() {
        timer?.invalidate()
        timer = nil
        guard let door else { return }
        for (id, window) in waiting {
            guard Self.windows().contains(where: { $0 === window }) else {
                waiting[id] = nil
                door.refuse(id, "그 문서의 창이 닫혔다")
                continue
            }
            // 아직 채비가 끝나지 않은 것은 채비가 끝나면 다시 온다.
            guard door.isTried(id) else { continue }
            // 해 보는 동안 암호를 걸었거나 두컴 AI에게 요청했을 수 있다.
            guard mayEdit(id, window) else {
                waiting[id] = nil
                continue
            }
            guard window.isResting else { continue }
            window.finishTyping()
            let recorded = window.session.recorded
            guard door.put(id, into: window.session) else { continue }
            waiting[id] = nil
            if window.session.recorded != recorded { window.assistantChangedDocument() }
        }
        guard waiting.keys.contains(where: door.isTried) else { return }
        let own = Timer(timeInterval: 0.2, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.put() } }
        RunLoop.main.add(own, forMode: .common)
        timer = own
    }
}
