import AppKit

/// 문서 여럿을 닫기 전에 저장할지 하나씩 묻는다. 모두에게 답을 들을 때까지 아무것도 닫지 않는다. 하나씩 묻고 닫으면 취소했을 때 앞의 문서는 이미 닫혀, 되돌리기 이력과 저장한 적 없는 문서를 돌려놓을 수 없다.
@MainActor
final class CloseAsker: NSObject {
    /// 물을 문서들. 물을 때마다 다시 읽는다.
    var documents: () -> [NSDocument] = { [] }
    /// 어디까지 고쳤는지. 시험은 이것을 바꾼다.
    var mark: (NSDocument) -> String = { ($0 as? HancomDocument)?.mark ?? "" }
    /// 무엇을 하려고 닫는가. 열려 있는 창을 먼저 닫으라고 할 때 말한다.
    private let what: String
    private var then: ((Bool) -> Void)?
    /// 묻는 사이에 닫을 까닭이 없어졌다. 듣던 답까지만 듣고 더 묻지 않는다.
    private var isCalledOff = false
    /// 지금 저장할지 묻고 있는 문서
    private(set) weak var asking: NSDocument?
    /// 닫아도 된다고 한 문서와, 그때 어디까지 고쳤는지. 다른 문서를 묻는 사이에 더 고쳤으면 다시 묻는다.
    private var agreed: [ObjectIdentifier: String] = [:]

    init(before what: String = "닫기") { self.what = what }

    var isAsking: Bool { then != nil }

    /// 모두 닫아도 된다고 했으면 참, 하나라도 취소하거나 저장하지 못했거나 대화상자가 열려 있으면 거짓을 준다. 어느 쪽이든 닫지는 않는다. 묻는 중에 또 부르면 묻고 있는 문서를 앞으로 가져온다.
    func ask(_ then: @escaping (Bool) -> Void) {
        guard self.then == nil else { return asking?.windowControllers.first?.window.map(Tabs.bring) ?? () }
        (self.then, agreed, isCalledOff) = (then, [:], false)
        next()
    }

    /// 닫을 까닭이 없어졌다. 뜬 시트는 사람이 답할 때까지 두지만, 그 답으로 닫지 않는다.
    func callOff() { if then != nil { isCalledOff = true } }

    private func next() {
        for own in documents() {
            let isAgreed = agreed[ObjectIdentifier(own)].map { $0 == mark(own) } ?? false
            if (own as? HancomDocument)?.holdsLeaving(isAsked: isAgreed, before: what) == true { return finish(false) }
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

    private func finish(_ isAgreed: Bool) {
        let own = then
        then = nil
        if !isAgreed { for case let own as HancomDocument in documents() { own.keepRequest() } }
        own?(isAgreed)
    }
}
