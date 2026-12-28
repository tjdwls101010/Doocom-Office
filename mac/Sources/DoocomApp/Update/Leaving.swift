import AppKit

/// 새 판으로 다시 켜려고 앱을 끝내는 일: 저장을 모두 묻고 문서를 닫은 뒤에야 업데이트에 알리고, 바뀐 앱이 그 문서들을 다시 연다.
///
/// 물음이 먼저다. 업데이트에 먼저 알리면 저장 묻기에서 취소해도 거둘 수 없고, 나중에 그냥 꺼도 앱이 다시 켜진다. 닫는 것은 모두에게 답을 들은 뒤다. 하나씩 묻고 닫으면 취소했을 때 앞의 문서는 이미 닫혀, 되돌리기 이력과 저장한 적 없는 문서를 돌려놓을 수 없다.
@MainActor
final class Leaving: NSObject {
    /// 시험은 다른 것을 넣는다.
    static var shared = Leaving(store: .standard)

    private static let key = "reopenAfterUpdate"
    private let store: UserDefaults?
    /// 다시 켜려고 닫은 문서들. 닫은 뒤에도 마지막 경로를 알아야 하므로 붙든다.
    private var closed: [NSDocument] = []
    /// 업데이트에 다시 켜라고 했다. 이제 앱이 어떻게 끝나든 다시 켜진다.
    private(set) var willRelaunch = false
    private var then: ((Bool) -> Void)?
    /// 묻는 사이에 업데이트를 취소했거나 실패했다. 듣던 답까지만 듣고 더 묻지 않는다.
    private var isCalledOff = false
    /// 지금 저장할지 묻고 있는 문서
    private weak var asking: NSDocument?
    /// 닫아도 된다고 한 문서와, 그때 어디까지 고쳤는지. 다른 문서를 묻는 사이에 더 고쳤으면 다시 묻는다.
    private var agreed: [ObjectIdentifier: String] = [:]
    /// 닫은 문서들을 다 다시 열었다. 업데이트 창이 그 뒤에 가려지지 않게 한다.
    var onBack: () -> Void = {}
    /// 열려 있는 문서들. 시험은 이것을 바꾼다.
    var documents: () -> [NSDocument] = { NSDocumentController.shared.documents }

    init(store: UserDefaults?) { self.store = store }

    /// 문서마다 저장할지 묻는다. 모두 닫아도 된다고 했으면 참, 하나라도 취소하거나 저장하지 못했거나 대화상자가 열려 있으면 거짓이다. 어느 쪽이든 닫지는 않는다. 묻는 중에 또 부르면 묻고 있는 문서를 앞으로 가져온다.
    func ask(_ then: @escaping (Bool) -> Void) {
        guard self.then == nil else { return asking?.windowControllers.first?.window?.makeKeyAndOrderFront(nil) ?? () }
        (self.then, agreed, isCalledOff) = (then, [:], false)
        next()
    }

    /// 다시 켤 까닭이 없어졌다. 뜬 시트는 사람이 답할 때까지 두지만, 그 답으로 앱을 끝내지 않는다.
    func callOff() { if then != nil { isCalledOff = true } }

    private func next() {
        for own in documents() {
            let isAgreed = agreed[ObjectIdentifier(own)].map { $0 == mark(own) } ?? false
            if (own as? HancomDocument)?.holdsLeaving(isAsked: isAgreed) == true { return finish(false) }
            // 저장에 답한 문서에서 그사이 두컴 AI에게 새로 부탁했을 수 있다.
            if isAgreed, (own as? HancomDocument)?.waitsForAssistant() == true { return finish(false) }
            if isAgreed { continue }
            asking = own
            return own.canClose(withDelegate: self, shouldClose: #selector(answered(_:shouldClose:info:)), contextInfo: nil)
        }
        finish(true)
    }

    @objc private func answered(_ document: NSDocument, shouldClose: Bool, info: UnsafeMutableRawPointer?) {
        asking = nil
        guard shouldClose, !isCalledOff else { return finish(false) }
        agreed[ObjectIdentifier(document)] = mark(document)
        next()
    }

    /// 어디까지 고쳤는지. 시험은 이것을 바꾼다.
    var mark: (NSDocument) -> String = { ($0 as? HancomDocument)?.mark ?? "" }

    private func finish(_ isAgreed: Bool) {
        let own = then
        then = nil
        if !isAgreed { HancomDocument.keepRequests() }
        own?(isAgreed)
    }

    /// 닫아도 된다고 들은 문서들을 닫는다. 이어서 업데이트에 다시 켜라고 한다.
    func close() {
        willRelaunch = true
        closed = documents()
        for own in closed {
            // 곧 앱이 끝난다. 놓기만 하면 AI의 프로세스를 끝내던 스레드가 앱과 함께 사라져 프로세스가 남는다.
            for case let window as DocumentWindowController in own.windowControllers { window.assistant?.close(waits: true) }
            own.close()
        }
    }

    /// 닫은 문서들을 다시 연다. 업데이트가 실패했거나, 앱이 끝나지 않았다. 끝나지 않은 것이면(`stillRelaunches`) 나중에 끌 때 다시 켜지므로 그때 열려 있던 문서를 적는다.
    func putBack(stillRelaunches: Bool = false) {
        willRelaunch = stillRelaunches
        let own = Self.paths(closed).map { URL(filePath: $0) }
        closed = []
        if !own.isEmpty { Self.open(own) { [weak self] in self?.onBack() } }
    }

    /// 앱이 정말 끝난다. 닫은 뒤에 새로 연 문서도 적는다. 저장하지 않고 닫은 새 문서는 열 것이 없다. 다시 켜지지 않을 것이면 적지 않는다.
    func write() {
        guard willRelaunch else { return }
        store?.set(Self.paths(closed + documents()), forKey: Self.key)
    }

    private static func paths(_ own: [NSDocument]) -> [String] {
        var out: [String] = []
        for case let path? in own.map({ $0.fileURL?.path }) where !out.contains(path) { out.append(path) }
        return out
    }

    /// 다시 켠 앱이 적어 둔 문서들을 연다. 읽으면 바로 지워, 여는 데 실패해도 다음에 또 열지 않는다. AppKit이 되살린 문서는 이미 열려 있어 겹치지 않는다.
    func reopen() {
        guard let own = store?.stringArray(forKey: Self.key) else { return }
        store?.removeObject(forKey: Self.key)
        Self.open(own.filter { FileManager.default.fileExists(atPath: $0) }.map { URL(filePath: $0) }) {}
    }

    /// 시험은 문서를 열지 않고 이것을 바꾼다.
    static var open: ([URL], @escaping @MainActor () -> Void) -> Void = { files, then in
        var left = files.count
        for url in files {
            NSDocumentController.shared.openDocument(withContentsOf: url, display: true) { _, _, error in
                if let error { NSApp.presentError(error) }
                left -= 1
                if left == 0 { then() }
            }
        }
    }
}
