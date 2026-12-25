import Foundation

/// 문서 하나의 복구본을 언제 쓰고 지울지 정한다.
@MainActor
final class RecoveryKeeper {
    struct Timing {
        /// 이만큼 쉬면 쓴다.
        var pause: TimeInterval = 2
        /// 쉬지 않고 고쳐도 이만큼마다 쓴다.
        var limit: TimeInterval = 30
    }

    private weak var document: HancomDocument?
    let slot: RecoverySlot
    private let timing: Timing
    /// 아직 복구본에 없는 것을 처음 고친 때와 마지막으로 고친 때
    private var pending: (first: Date, last: Date)?
    private var isWaiting = false
    private var isWriting = false
    /// 같은 까닭으로 쓸 때마다 알리지 않는다.
    private var hasWarned = false

    init(for document: HancomDocument, slot: RecoverySlot, timing: Timing = Timing()) { (self.document, self.slot, self.timing) = (document, slot, timing) }

    /// 글자를 칠 때마다 불린다. 때를 적어 두기만 한다.
    func changed() {
        let now = Date()
        pending = (pending?.first ?? now, now)
        wait()
    }

    /// 저장했거나 버리기로 했다.
    func discard() {
        pending = nil
        slot.remove()
    }

    private func wait() {
        guard !isWaiting, !isWriting, let pending else { return }
        isWaiting = true
        let due = min(pending.last.addingTimeInterval(timing.pause), pending.first.addingTimeInterval(timing.limit))
        // 주 큐에 맡기면 메뉴나 모달 창이 떠 있는 동안 멈춘다.
        let timer = Timer(timeInterval: max(0, due.timeIntervalSinceNow), repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.isWaiting = false
                self?.writeIfDue()
            }
        }
        RunLoop.main.add(timer, forMode: .common)
    }

    private func writeIfDue() {
        guard let pending, let document, let session = document.session else { return }
        let now = Date()
        guard now >= pending.last.addingTimeInterval(timing.pause) || now >= pending.first.addingTimeInterval(timing.limit) else { return wait() }
        // 되돌려서 저장된 내용과 같아졌으면 되살릴 것이 없다.
        guard session.state?.modified == true else { return discard() }
        // 글자를 조합하는 동안에는 떼어 낼 수 없다. 조금 뒤에 다시 본다.
        guard let snapshot = session.snapshot() else {
            self.pending = (now, now)
            return wait()
        }
        self.pending = nil
        isWriting = true
        let info = RecoveryInfo(name: document.fileURL?.lastPathComponent ?? document.displayName, original: document.fileURL, written: now)
        slot.write(snapshot, info) { [weak self] failure in
            RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated { self?.wrote(failure) } }
        }
    }

    private func wrote(_ failure: String?) {
        isWriting = false
        if let failure, !hasWarned {
            let window = document?.windowControllers.first as? DocumentWindowController
            window?.say("갑자기 끝날 때를 대비한 복구본을 남기지 못했습니다. 자주 저장해 주세요. \(failure)", isUrgent: true)
        }
        hasWarned = failure != nil
        wait()
    }
}
