import AppKit
import DoocomKit
import Sparkle

/// 받을 수 있는 새 판 하나
struct Release: Equatable, Codable {
    let version: String
    /// 바뀐 점. 마크다운이다.
    let news: String
    /// 앞뒤를 견주는 번호. 시험판은 같은 번호의 정식판보다 낮다(`0.5.0fc1` < `0.5.0`).
    var build: String?
}

/// 업데이트가 지금 어디까지 왔는가. 화면들은 이 값만 본다.
enum UpdatePhase: Equatable {
    case none, checking, latest
    /// 받을지 사람에게 묻는다.
    case found(Release)
    /// 받는 중. 전체 크기를 모르면 비율이 없다.
    case downloading(Release, Double?)
    /// 다 받아 확인하고 푸는 중이다. 이제 멈출 수 없지만 금방 끝난다.
    case unpacking(Release)
    /// 다시 켜기만 하면 된다. 앱이 어떻게 끝나든 그때 바뀐다. `canCancel`이면 아직 거둘 수 있다. 아니면 이미 다시 켜라고 했으므로, 그냥 꺼도 다시 켜진다.
    case ready(Release, canCancel: Bool)
    /// 문서를 모두 닫았고 앱이 곧 끝난다.
    case quitting(Release)
    case failed(UpdateTrouble)
}

/// 업데이트하지 못한 까닭과, 사람이 할 수 있는 일
struct UpdateTrouble: Equatable {
    enum Way { case again, download }

    let text: String
    let ways: [Way]
    init(_ text: String, _ ways: [Way] = [.again, .download]) { (self.text, self.ways) = (text, ways) }

    static let place = UpdateTrouble("앱이 있는 곳을 바꿀 수 없습니다. \(Brand.current.name)를 Applications 폴더로 옮긴 뒤 다시 켜세요.", [])
}

/// 새 판을 확인하고 받고 바꾸는 엔진. 시험은 Sparkle 대신 가짜를 넣는다.
@MainActor
protocol UpdateEngine: AnyObject {
    /// 하루 한 번의 확인을 시작하거나 그만둔다.
    func start(checksDaily: Bool) throws
    /// 사람이 시킨 확인. 자동 확인이 도는 중이면 그것이 끝난 뒤에 한다.
    func check()
    /// 찾은 새 판을 받는다.
    func install()
    /// 찾은 새 판을 이번에는 받지 않는다.
    func dismiss()
    /// 확인하거나 받던 것을 멈춘다.
    func stop()
    /// 앱을 끝내고 바꾼 뒤 다시 켠다. 저장을 모두 물은 뒤에 부른다. 끝나지 않아 다시 부르면 다시 끝낸다.
    func relaunch()
    /// 받아 둔 새 판을 거둔다. 그 판을 영영 건너뛰지는 않는다.
    func cancel()
}

/// 앱에 하나 있는 업데이트의 상태. 엔진이 여기에 적고 화면이 여기서 읽는다.
@MainActor
final class Updates {
    static let changed = Notification.Name("UpdatesChanged")
    /// 시험은 다른 것을 넣는다.
    static var shared = Updates(store: nil)

    private let store: UserDefaults?
    /// 지금 켜져 있는 앱의 버전
    let version: String
    private(set) var engine: (any UpdateEngine)?

    var phase = UpdatePhase.none {
        didSet {
            guard phase != oldValue else { return }
            // 저장을 묻는 사이에 취소했거나 실패했다. 옛 물음의 답이 나중에 준비된 업데이트를 켜지 않게 한다.
            if case .ready = phase {} else if phase.stage != .quitting { leaving.asker.callOff() }
            // 다시 켜라고 한 뒤에 업데이트가 실패했다. 닫은 것을 돌려놓는다.
            if leaving.willRelaunch, [.failed, .none].contains(phase.stage) { leaving.putBack() }
            tell()
        }
    }
    let leaving: Leaving
    /// 자동 확인이 찾아 조용히 알리는 새 판. 확인은 하루에 한 번이므로, 그사이 앱을 다시 켜도 알림이 남게 적어 둔다.
    private(set) var offer: Release? { didSet { if offer != oldValue { save(); tell() } } }

    /// `build`는 지금 앱의 견주는 번호(`CFBundleVersion`)다. 없으면 버전으로 견준다.
    init(store: UserDefaults?, version: String = Brand.current.version, build: String? = nil, leaving: Leaving? = nil) {
        (self.store, self.version, self.leaving) = (store, version, leaving ?? .shared)
        offer = store?.data(forKey: "updateOffer").flatMap { try? JSONDecoder().decode(Release.self, from: $0) }
        // 이미 올라왔으면 옛 알림이다.
        if let own = offer, SUStandardVersionComparator.default.compareVersion(own.build ?? own.version, toVersion: build ?? version) != .orderedDescending { offer = nil; save() }
    }

    private func save() { store?.set(offer.flatMap { try? JSONEncoder().encode($0) }, forKey: "updateOffer") }
    private func tell() { NotificationCenter.default.post(name: Self.changed, object: self) }

    /// 업데이트할 수 있는 앱인가. 묶음 없이 돌거나 확인할 열쇠가 없으면 아니다.
    var isAvailable: Bool { engine != nil }

    /// 엔진을 잇고 하루 한 번의 확인을 시작한다. 시작하지 못하면 업데이트가 없는 앱처럼 둔다.
    func use(_ engine: any UpdateEngine, checksDaily: Bool) {
        self.engine = engine
        do { try engine.start(checksDaily: checksDaily) } catch {
            NSLog("업데이트를 시작하지 못했다: %@", error.localizedDescription)
            self.engine = nil
        }
        tell()
    }

    /// 자동 확인의 결과. 없으면 전에 알린 것도 거둔다(내렸거나 이미 올라왔다).
    func note(_ found: Release?) { offer = found }

    /// 첫 화면과 상태줄에 조용히 둘 단추의 이름. 보일 것이 없으면 `nil`이다.
    var badge: String? {
        switch phase {
        case .downloading(let own, _), .unpacking(let own): "\(own.version) 받는 중"
        case .ready(let own, _), .quitting(let own): Wording.with("으로", "로", after: own.version) + " 다시 켜기"
        case .found(let own): Wording.with("으로", "로", after: own.version) + " 업데이트"
        case .none, .checking, .latest, .failed: offer.map { Wording.with("으로", "로", after: $0.version) + " 업데이트" }
        }
    }

    // MARK: 사람이 하는 일

    /// 업데이트 창을 열었다. 하던 일이 있으면 그것을 보이고, 없으면 새로 확인한다. 창을 닫아 둔 사이에 실패했으면 까닭부터 보인다: 바로 다시 확인하면 늘 실패하는 Mac에서는 까닭을 볼 길이 없다.
    func open() {
        switch phase {
        case .none, .latest: check()
        default: break
        }
    }

    func check() {
        guard let engine else { return }
        guard Self.canReplace() else { return phase = .failed(.place) }
        phase = .checking
        engine.check()
    }

    func install() {
        guard case .found(let own) = phase else { return }
        // 엔진의 답을 기다리지 않는다. 그사이 창을 닫으면 '나중에'로 읽혀, 받는 것이 보이지 않게 된다.
        phase = .downloading(own, nil)
        engine?.install()
    }

    /// 창을 닫았거나 '나중에'를 눌렀다. 받는 중이면 뒤에서 이어 받고, 새 판은 조용한 단추로 남는다.
    func later() {
        switch phase {
        case .found(let own):
            phase = .none
            offer = own
            engine?.dismiss()
        case .checking: stop()
        case .latest, .failed: phase = .none
        case .none, .downloading, .unpacking, .ready, .quitting: break
        }
    }

    func stop() {
        guard [.checking, .downloading].contains(phase.stage) else { return }
        if case .downloading(let own, _) = phase { offer = own }
        phase = .none
        engine?.stop()
    }

    func relaunch() {
        guard case .ready = phase else { return }
        leaving.asker.ask { [weak self] isAgreed in
            guard let self, isAgreed else { return }
            // 묻는 동안 업데이트를 취소했거나 실패했다. 아무것도 닫지 않는다.
            guard case .ready(let own, _) = self.phase else { return HancomDocument.keepRequests() }
            self.phase = .quitting(own)
            self.leaving.close()
            self.engine?.relaunch()
        }
    }

    /// 다 닫았는데도 앱이 끝나지 않는다. 닫은 것을 돌려놓고 다시 누를 수 있게 한다. 새 판은 그대로 준비돼 있다.
    func stayed() {
        guard case .quitting(let own) = phase else { return }
        phase = .ready(own, canCancel: false)
        leaving.putBack(stillRelaunches: true)
    }

    func cancel() {
        guard case .ready(let own, true) = phase else { return }
        phase = .none
        offer = own
        engine?.cancel()
    }

    // MARK: 앱이 있는 곳

    /// 앱을 바꿔 넣을 수 있는 자리인가. dmg 안에서 바로 켰거나, macOS가 격리해 다른 곳에서 띄웠으면 바꿀 수 없다. 시험은 이것을 바꾼다.
    static var canReplace: () -> Bool = {
        let own = Bundle.main.bundleURL
        let isReadOnly = (try? own.resourceValues(forKeys: [.volumeIsReadOnlyKey]))?.volumeIsReadOnly ?? false
        return !isReadOnly && !own.path.contains("/AppTranslocation/")
    }
}

extension UpdatePhase {
    enum Stage { case none, checking, latest, found, downloading, unpacking, ready, quitting, failed }

    /// 딸린 값을 뺀 갈래. 비율이 바뀔 때마다 화면을 새로 만들지 않게 한다.
    var stage: Stage {
        switch self {
        case .none: .none
        case .checking: .checking
        case .latest: .latest
        case .found: .found
        case .downloading: .downloading
        case .unpacking: .unpacking
        case .ready: .ready
        case .quitting: .quitting
        case .failed: .failed
        }
    }

    var release: Release? {
        switch self {
        case .found(let own), .downloading(let own, _), .unpacking(let own), .ready(let own, _), .quitting(let own): own
        case .none, .checking, .latest, .failed: nil
        }
    }
}
