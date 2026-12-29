import AppKit
import DoocomKit
import Sparkle

/// Sparkle을 우리 상태로 옮긴다. Sparkle의 말은 이 파일 밖으로 나가지 않는다.
///
/// 자동 확인이 새 판을 찾으면 버전과 바뀐 점만 적고 바로 `dismiss`로 답한다. 답을 쥐고 있으면 다음 날의 확인이 막히고, 사람이 시킨 확인도 새로 묻지 않는다.
@MainActor
final class SparkleEngine: NSObject, UpdateEngine {
    private let updates: Updates
    private var updater: SPUUpdater?
    /// Sparkle이 기다리는 답. 한 번만 부를 수 있어, 부르면 비운다.
    private var answer: ((SPUUserUpdateChoice) -> Void)?
    private var cancellation: (() -> Void)?
    /// 끝내기를 취소한 뒤에 다시 끝내는 길
    private var retry: (() -> Void)?
    private var expected: UInt64 = 0
    private var received: UInt64 = 0
    /// 자동 확인이 도는 중에 사람이 시킨 확인
    private var waiting: NSKeyValueObservation?

    init(_ updates: Updates) { self.updates = updates }

    /// 앱 묶음이고 확인할 열쇠가 있을 때만 만든다.
    static func make(_ updates: Updates, bundle: Bundle = .main) -> SparkleEngine? {
        guard bundle.bundleURL.pathExtension == "app", bundle.object(forInfoDictionaryKey: "SUPublicEDKey") != nil else { return nil }
        return SparkleEngine(updates)
    }

    func start(checksDaily: Bool) throws {
        let isNew = updater == nil
        let own = updater ?? SPUUpdater(hostBundle: .main, applicationBundle: .main, userDriver: self, delegate: self)
        updater = own
        // 같은 값을 다시 적어도 Sparkle은 확인의 차례를 새로 잡는다.
        if own.automaticallyChecksForUpdates != checksDaily { own.automaticallyChecksForUpdates = checksDaily }
        if isNew { try own.start() }
    }

    func check() {
        guard let updater else { return }
        if isFree(updater) {
            waiting = nil
            return updater.checkForUpdates()
        }
        guard waiting == nil else { return }
        // Sparkle은 확인할 수 있다고 먼저 말하고 앞의 확인을 나중에 닫는다. 듣는 자리에서 바로 부르면 말없이 거절된다.
        waiting = updater.observe(\.canCheckForUpdates, options: [.new]) { [weak self] _, _ in
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.checkLater() } }
        }
    }

    private func isFree(_ updater: SPUUpdater) -> Bool { updater.canCheckForUpdates && !updater.sessionInProgress }

    private func checkLater() {
        guard waiting != nil, let updater, isFree(updater) else { return }
        waiting = nil
        // 기다리는 사이에 창을 닫았으면 확인하지 않는다.
        if updates.phase == .checking { updater.checkForUpdates() }
    }

    func install() { reply(.install) }
    func dismiss() { reply(.dismiss) }
    func cancel() { reply(.skip) }

    func stop() {
        waiting = nil
        let own = cancellation
        cancellation = nil
        own?()
    }

    func relaunch() {
        if let retry { retry() } else { reply(.install) }
        watchQuitting()
    }

    private func reply(_ choice: SPUUserUpdateChoice) {
        let own = answer
        answer = nil
        own?(choice)
    }

    /// 문서를 모두 닫은 뒤라 보통은 곧 끝난다. 그래도 끝나지 않으면(그사이 문서를 새로 열어 저장을 묻다 취소했다) 다시 누를 수 있게 한다. 다시 끝내는 길이 오기 전에는 누를 것이 없으므로 기다린다.
    private func watchQuitting() {
        watch?.cancel()
        watch = Task { [weak self] in
            var calm = 0
            while calm < 10 {
                try? await Task.sleep(for: .milliseconds(500))
                guard let self, !Task.isCancelled else { return }
                calm = self.retry == nil || Self.isAsking() ? 0 : calm + 1
            }
            self?.updates.stayed()
        }
    }
    private var watch: Task<Void, Never>?

    private static func isAsking() -> Bool { NSApp.modalWindow != nil || NSApp.windows.contains { $0.attachedSheet != nil } || ExportJob.running > 0 }

    private static func described(_ item: SUAppcastItem) -> Release { Release(version: item.displayVersionString, news: item.itemDescription ?? "", build: item.versionString) }

    /// 사람이 아는 말로 바꾼 까닭. 원래 말은 기록에 남긴다.
    static func trouble(_ error: NSError) -> UpdateTrouble {
        var chain = [error]
        while let next = chain.last?.userInfo[NSUnderlyingErrorKey] as? NSError, chain.count < 8 { chain.append(next) }
        if chain.contains(where: { $0.domain == NSURLErrorDomain && [NSURLErrorNotConnectedToInternet, NSURLErrorDataNotAllowed].contains($0.code) }) { return UpdateTrouble("인터넷에 연결되어 있지 않습니다. 연결한 뒤 다시 시도하세요.", [.again]) }
        if chain.contains(where: { $0.domain == NSURLErrorDomain && $0.code == NSURLErrorNetworkConnectionLost }) { return UpdateTrouble("다운로드 중 연결이 끊어졌습니다. 다시 시도하세요.") }
        if chain.contains(where: { $0.domain == NSURLErrorDomain }) { return UpdateTrouble("서버에 연결할 수 없습니다. 잠시 후 다시 시도하세요.") }
        guard error.domain == SUSparkleErrorDomain, let code = SUError(rawValue: OSStatus(error.code)) else { return UpdateTrouble("업데이트할 수 없습니다. \(error.localizedDescription)") }
        return switch code {
        case .runningFromDiskImageError, .runningTranslocated: .place
        case .signatureError, .validationError: UpdateTrouble("다운로드한 파일이 원본과 달라 설치하지 않았습니다. 지금 앱은 변경되지 않았습니다.")
        case .installationError where chain.contains { $0.code == Int(SUError.signatureError.rawValue) || $0.code == Int(SUError.validationError.rawValue) }: UpdateTrouble("다운로드한 파일이 원본과 달라 설치하지 않았습니다. 지금 앱은 변경되지 않았습니다.")
        case .appcastParseError, .appcastError: UpdateTrouble("새 버전 정보를 신뢰할 수 없습니다. 잠시 후 다시 시도하세요.")
        case .downloadError: UpdateTrouble("새 버전을 다운로드할 수 없습니다. 잠시 후 다시 시도하세요.")
        case .installationWriteNoPermissionError, .authenticationFailure: UpdateTrouble("앱을 업데이트할 권한이 없습니다. 새 버전을 직접 다운로드하여 설치하세요.", [.download])
        default: UpdateTrouble("업데이트할 수 없습니다. 지금 앱은 변경되지 않았습니다.")
        }
    }
}

// MARK: Sparkle이 부르는 것

extension SparkleEngine: SPUUpdaterDelegate {
    /// 내보낼 앱 그대로 이 Mac의 서버로 시험할 수 있게 한다. 목록과 파일의 서명을 늘 확인하므로 주소를 바꿔도 가짜는 설치되지 않는다.
    func feedURLString(for updater: SPUUpdater) -> String? { UserDefaults.standard.string(forKey: "updateFeed") }

    /// 새 판이 없다. 전에 알린 것이 있으면 거둔다.
    func updaterDidNotFindUpdate(_ updater: SPUUpdater, error: any Error) { updates.note(nil) }
}

extension SparkleEngine: SPUUserDriver {
    /// Info.plist에서 자동 확인을 켜 두어 묻지 않는다. 그래도 물으면 설정대로 답한다.
    func show(_ request: SPUUpdatePermissionRequest, reply: @escaping (SUUpdatePermissionResponse) -> Void) { reply(SUUpdatePermissionResponse(automaticUpdateChecks: updater?.automaticallyChecksForUpdates ?? false, sendSystemProfile: false)) }

    /// 사람이 이미 창을 닫았으면 이 확인은 바라는 것이 아니다. 답을 쥐고 있으면 다음 날의 확인까지 막힌다. 새 확인이 차례를 기다리는 중이면 지금 오는 것은 앞의 확인의 것이다.
    private var isWanted: Bool { updates.phase == .checking && waiting == nil }

    func showUserInitiatedUpdateCheck(cancellation: @escaping () -> Void) {
        guard isWanted else { return cancellation() }
        self.cancellation = cancellation
    }

    func showUpdateFound(with item: SUAppcastItem, state: SPUUserUpdateState, reply: @escaping (SPUUserUpdateChoice) -> Void) {
        cancellation = nil
        let own = Self.described(item)
        updates.note(own)
        guard state.userInitiated, isWanted else { return reply(.dismiss) }
        answer = reply
        // 앞서 받아 둔 것이 설치를 기다리는 중이면 다시 켜기만 남았다. 이때 거두면 Sparkle이 이 판을 영영 건너뛰므로 거두는 길을 두지 않는다.
        updates.phase = state.stage == .installing ? .ready(own, canCancel: false) : .found(own)
    }

    // 바뀐 점은 목록 안에 들어 있어 따로 받지 않는다.
    func showUpdateReleaseNotes(with downloadData: SPUDownloadData) {}
    func showUpdateReleaseNotesFailedToDownloadWithError(_ error: any Error) {}

    func showUpdateNotFoundWithError(_ error: any Error, acknowledgement: @escaping () -> Void) {
        cancellation = nil
        if isWanted { updates.phase = Self.unfit(error as NSError).map(UpdatePhase.failed) ?? .latest }
        acknowledgement()
    }

    /// 더 새 판이 있지만 이 Mac에서 쓸 수 없으면 그 까닭. '최신'이라고 하면 왜 새 기능이 없는지 알 수 없다.
    static func unfit(_ error: NSError) -> UpdateTrouble? {
        let reason = (error.userInfo[SPUNoUpdateFoundReasonKey] as? NSNumber).flatMap { SPUNoUpdateFoundReason(rawValue: $0.int32Value) }
        let next = (error.userInfo[SPULatestAppcastItemFoundKey] as? SUAppcastItem).map { "새 버전 \($0.displayVersionString)" } ?? "새 버전"
        return switch reason {
        case .systemIsTooOld: UpdateTrouble("\(Wording.with("은", "는", after: next)) 이 Mac의 macOS에서 사용할 수 없습니다. macOS를 업데이트한 후 다시 확인하세요.", [])
        case .systemIsTooNew, .hardwareDoesNotSupportARM64: UpdateTrouble("\(Wording.with("은", "는", after: next)) 이 Mac에서 사용할 수 없습니다.", [])
        default: nil
        }
    }

    func showUpdaterError(_ error: any Error, acknowledgement: @escaping () -> Void) {
        let isUnwanted = updates.phase == .none || waiting != nil
        (cancellation, answer, retry) = (nil, nil, nil)
        watch?.cancel()
        NSLog("업데이트하지 못했다: %@", String(describing: error))
        // 관리자 암호를 묻는 창에서 취소한 것은 실패가 아니다.
        let isCanceled = (error as NSError).domain == SUSparkleErrorDomain && (error as NSError).code == Int(SUError.installationCanceledError.rawValue)
        if !isUnwanted { updates.phase = isCanceled ? .none : .failed(Self.trouble(error as NSError)) }
        acknowledgement()
    }

    func showDownloadInitiated(cancellation: @escaping () -> Void) {
        // 받기가 시작되기 전에 취소했다. 두면 끝까지 받아, 앱을 끌 때 바뀐다.
        guard updates.phase.stage == .downloading else { return cancellation() }
        (self.cancellation, expected, received) = (cancellation, 0, 0)
        updates.phase.release.map { updates.phase = .downloading($0, nil) }
    }

    func showDownloadDidReceiveExpectedContentLength(_ expectedContentLength: UInt64) { expected = expectedContentLength }

    func showDownloadDidReceiveData(ofLength length: UInt64) {
        received += length
        // 말한 크기보다 많이 오기도 한다.
        guard case .downloading(let own, _) = updates.phase, expected > 0 else { return }
        updates.phase = .downloading(own, min(1, (Double(received) / Double(expected) * 100).rounded() / 100))
    }

    func showDownloadDidStartExtractingUpdate() {
        cancellation = nil
        updates.phase.release.map { updates.phase = .unpacking($0) }
    }

    func showExtractionReceivedProgress(_ progress: Double) {}

    func showReady(toInstallAndRelaunch reply: @escaping (SPUUserUpdateChoice) -> Void) {
        // 다 받는 사이에 취소했으면 받은 것을 거둔다. `dismiss`로 답하면 앱을 끌 때 바뀐다.
        guard let own = updates.phase.release else { return reply(.skip) }
        answer = reply
        updates.phase = .ready(own, canCancel: true)
    }

    func showInstallingUpdate(withApplicationTerminated applicationTerminated: Bool, retryTerminatingApplication: @escaping () -> Void) { retry = retryTerminatingApplication }

    func showUpdateInstalledAndRelaunched(_ relaunched: Bool, acknowledgement: @escaping () -> Void) { acknowledgement() }

    /// 이 확인이 끝났다. 실패와 최신은 사람이 읽을 때까지 둔다.
    func dismissUpdateInstallation() {
        (cancellation, answer, retry) = (nil, nil, nil)
        // 다시 끝내는 길이 오지 않으므로, 두면 앱이 꺼질 때까지 0.5초마다 돈다.
        watch?.cancel()
        // 앞의 확인이 닫히기를 기다리는 새 확인이 있으면, 이 말은 앞의 것에 대한 것이다.
        if waiting == nil, ![.latest, .failed, .none].contains(updates.phase.stage) { updates.phase = .none }
    }
}
