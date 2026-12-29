import DoocomKit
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
    /// 떼어 내지 못한 뒤에 다시 볼 때
    private var retry: Date?
    private var isWaiting = false
    private var isWriting = false
    /// 작업 기록에서 지난 때를 보러 가기 전의 문서와, 그것이 복구본으로 있는가. 저장한 문서에서 떠났으면 파일에 있으므로 쓰지 않는다.
    private var ahead: (snapshot: DocumentSnapshot, isWritten: Bool)?
    /// 저장하거나 버릴 때마다 달라진다. 그 전에 맡긴 쓰기가 뒤늦게 실패해도 알릴 까닭이 없다.
    private var round = 0
    /// 같은 까닭으로 쓸 때마다 알리지 않는다.
    private var hasWarned = false

    init(for document: HancomDocument, slot: RecoverySlot, timing: Timing = Timing()) { (self.document, self.slot, self.timing) = (document, slot, timing) }

    /// 글자를 칠 때마다 불린다. 때를 적어 두기만 한다.
    func changed() {
        let now = Date()
        pending = (pending?.first ?? now, now)
        wait()
    }

    /// 파일이 옮겨졌거나 이름이 바뀌었다. 복구본에는 되살려 저장할 자리도 적혀 있다.
    func moved() {
        if holdsLater { return ahead?.isWritten == true ? writeAhead() : () }
        if document?.session?.isModified == true { changed() }
    }

    /// 지난 때를 보고 있고, 쥐고 있는 사본이 지금 문서보다 뒤의 것인가. ⌘Z로 돌아간 채 기록에서 앞으로 갔으면 쥔 것이 더 옛것이다.
    private var holdsLater: Bool {
        guard let ahead, let session = document?.session, !session.history.leftBehind.isEmpty else { return false }
        return session.isBefore(ahead.snapshot)
    }

    /// 작업 기록에서 지난 때를 보러 간다. 저장하지 않은 것이 있으면 지금 써 둔다. 보는 동안에는 이 복구본을 그대로 둔다. 지난 때로 덮으면 뒤의 작업이 어디에도 없다.
    func keep() {
        guard !holdsLater, let session = document?.session else { return }
        guard let snapshot = session.snapshot() else {
            ahead = nil
            return session.isModified ? warn("문서의 복구본을 생성할 수 없습니다") : ()
        }
        ahead = (snapshot, false)
        if session.isModified { writeAhead() }
    }

    private func writeAhead() {
        guard let own = ahead?.snapshot else { return }
        ahead?.isWritten = true
        write(own)
    }

    /// 저장했다. 지난 때를 저장한 것이면 뒤의 작업은 이제 파일에도 없으므로 복구본으로 남긴다.
    func saved() {
        guard holdsLater, let session = document?.session, let own = ahead.flatMap({ session.following($0.snapshot) }) else { return discard() }
        // 저장은 띠를 거둔다. 이 뒤에 쓰지 못하면 다시 알린다.
        settle()
        ahead?.snapshot = own
        writeAhead()
    }

    /// 저장했거나 버리기로 했다.
    func discard() {
        (pending, retry, ahead) = (nil, nil, nil)
        round += 1
        settle()
        slot.remove()
    }

    private func wait() {
        guard !isWaiting, !isWriting, let pending else { return }
        isWaiting = true
        let due = retry ?? min(pending.last.addingTimeInterval(timing.pause), pending.first.addingTimeInterval(timing.limit))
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
        // 지난 때를 보고 있다. 떠나기 전에 써 둔 것이 가장 나중 것이다.
        guard !holdsLater else { return self.pending = nil }
        ahead = nil
        // 되돌려서 저장된 내용과 같아졌으면 되살릴 것이 없다.
        guard session.isModified else { return discard() }
        // 배치하지 못하는 문서면 떼어 낼 수 없다. 이어서 고치면 풀릴 수 있어 조금 뒤에 다시 본다.
        guard let snapshot = session.snapshot() else {
            // 한도의 셈은 이어 간다. 처음부터 다시 세면 쉬지 않고 치는 동안 끝없이 밀린다.
            retry = now.addingTimeInterval(min(timing.pause, 0.5))
            if now >= pending.first.addingTimeInterval(timing.limit * 3) { warn("문서의 복구본을 생성할 수 없습니다") }
            return wait()
        }
        write(snapshot)
    }

    private func write(_ snapshot: DocumentSnapshot) {
        guard let document else { return }
        (pending, retry, isWriting) = (nil, nil, true)
        let info = RecoveryInfo(name: document.fileURL?.lastPathComponent ?? document.displayName, original: document.fileURL, written: Date())
        slot.write(snapshot, info) { [weak self, round] failure in
            RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated { self?.wrote(failure, in: round) } }
        }
    }

    private func wrote(_ failure: String?, in round: Int) {
        isWriting = false
        if round != self.round { return wait() }
        if let failure { warn(failure) } else { settle() }
        wait()
    }

    private var window: DocumentWindowController? { document?.windowControllers.first as? DocumentWindowController }

    private func warn(_ failure: String) {
        guard !hasWarned else { return }
        hasWarned = true
        window?.warn(.noRecoveryCopy, "앱이 예기치 않게 종료될 때를 대비한 복구본을 저장할 수 없습니다. 자주 저장하세요. \(failure)")
    }

    /// 복구본이 다시 써졌거나 필요 없어졌다.
    private func settle() {
        guard hasWarned else { return }
        hasWarned = false
        window?.settle(.noRecoveryCopy)
    }
}
