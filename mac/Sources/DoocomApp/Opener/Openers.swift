import AppKit
import DoocomKit
import UniformTypeIdentifiers

/// 문서를 여는 앱을 macOS에 묻고 바꾸는 일. 시험은 가짜를 넣는다.
@MainActor
protocol OpenerSystem: AnyObject {
    /// hwp와 hwpx에 등록된 형식들 가운데 우리가 열 수 있는 것
    func types() -> [String]
    /// 지금 그 형식을 여는 앱
    func opener(of type: String) -> URL?
    func identifier(of app: URL) -> String?
    func app(_ identifier: String) -> URL?
    func set(_ app: URL, for type: String) async throws
}

/// hwp와 hwpx를 두 번 눌렀을 때 여는 앱. 앱에 하나 있고, 화면들은 이것을 본다.
///
/// 확장자 하나에 형식의 이름이 여럿 등록돼 있다(한컴, 다른 편집기, 우리가 저마다 적는다). 하나만 바꾸면 어떤 파일은 여전히 다른 앱으로 열려, 늘 모두를 함께 보고 바꾼다.
@MainActor
final class Openers {
    static let changed = Notification.Name("OpenersChanged")
    /// 시험은 다른 것을 넣는다.
    static var shared = Openers(WorkspaceOpeners(), store: .standard)

    struct App: Equatable {
        let identifier: String
        let url: URL
        var name: String { (FileManager.default.displayName(atPath: url.path) as NSString).deletingPathExtension }
    }

    enum Now: Equatable {
        /// 모두 우리다.
        case ours
        /// 모두 같은 다른 앱이다.
        case other(App)
        case mixed, none
    }

    /// 바꾸려다 멈춘 까닭
    enum Trouble { case place, some }

    private static let key = "openersBefore"
    private let system: any OpenerSystem
    private let store: UserDefaults?
    let own: App
    private(set) var now = Now.none
    private(set) var isBusy = false
    private(set) var trouble: Trouble?
    /// 우리로 바꾼 형식마다 그 전의 앱. 되돌릴 때 쓴다.
    private var before: [String: String] { didSet { store?.set(before, forKey: Self.key) } }

    init(_ system: any OpenerSystem, store: UserDefaults?, own: App = App(identifier: Bundle.main.bundleIdentifier ?? Brand.current.bundleId, url: Bundle.main.bundleURL)) {
        (self.system, self.store, self.own) = (system, store, own)
        before = store?.dictionary(forKey: Self.key) as? [String: String] ?? [:]
        now = read()
    }

    private func opener(of type: String) -> String? { system.opener(of: type).flatMap(system.identifier) }
    private func isOurs(_ type: String) -> Bool { opener(of: type) == own.identifier }

    /// Finder에서 바꿨을 수 있어 앱이 앞으로 올 때마다 다시 읽는다. 바꾸는 중이면 끝날 때 읽는다: macOS가 물으면 앱이 뒤로 갔다 온다.
    func refresh() {
        guard !isBusy else { return }
        let next = read()
        guard next != now else { return }
        (now, trouble) = (next, nil)
        tell()
    }

    private func read() -> Now {
        let apps = system.types().map { type in system.opener(of: type).flatMap { url in system.identifier(of: url).map { App(identifier: $0, url: url) } } }
        let known = apps.compactMap { $0 }
        guard let first = known.first else { return .none }
        guard known.count == apps.count, known.allSatisfy({ $0.identifier == first.identifier }) else { return .mixed }
        return first.identifier == own.identifier ? .ours : .other(first)
    }

    private func tell() { NotificationCenter.default.post(name: Self.changed, object: self) }

    /// 앱을 옮길 자리면 맡기지 않는다. dmg 안이나 받은 폴더의 앱을 기본으로 삼으면, 치우는 순간 문서가 열리지 않는다. 시험은 이것을 바꾼다.
    static var isSettled: () -> Bool = {
        let own = Bundle.main.bundleURL.standardizedFileURL.path
        let places = ["/Applications/", FileManager.default.homeDirectoryForCurrentUser.appending(path: "Applications").path + "/"]
        return Updates.canReplace() && places.contains(where: own.hasPrefix)
    }

    /// 전의 앱으로 되돌릴 수 있으면 그 이름. 앱이 여럿이면 하나의 이름으로 말할 수 없다. 지워진 앱은 세지 않는다.
    var former: String? {
        let own = before.filter { isOurs($0.key) }.compactMap { type in system.app(type.value).map { App(identifier: type.value, url: $0).name } }
        return Set(own).count > 1 ? "이전 앱" : own.first
    }

    /// 한 번이라도 두컴으로 바꿨는가. 첫 화면이 다시 권하지 않는다.
    private(set) var hasTaken: Bool { get { store?.bool(forKey: "openersTaken") ?? taken } set { taken = newValue; store?.set(newValue, forKey: "openersTaken") } }
    private var taken = false

    /// 두컴으로 연다. 형식마다 전의 앱을 **바꾸기 전에** 적는다. 바뀐 것을 보고 적으면, 늦게 바뀌거나 그사이 앱이 꺼졌을 때 돌아갈 곳을 잃는다. 바뀌지 않은 형식의 기록은 남아도 쓰이지 않는다: 지금 우리가 여는 형식만 되돌린다.
    func take() async {
        guard !isBusy else { return }
        guard Self.isSettled() else {
            trouble = .place
            return tell()
        }
        await change { type in
            let old = self.opener(of: type)
            guard old != self.own.identifier else { return nil }
            self.before[type] = old
            return self.own.url
        }
        if now == .ours { hasTaken = true }
    }

    /// 바꾸기 전의 앱으로 되돌린다. 지금도 우리가 여는 형식만이다. 그사이 Finder에서 고른 것을 덮지 않는다.
    func giveBack() async {
        guard !isBusy else { return }
        before = before.filter { isOurs($0.key) }
        await change { type in
            self.before[type].flatMap(self.system.app)
        }
        before = before.filter { isOurs($0.key) }
    }

    /// 형식마다 `next`가 준 앱으로 바꾼다. macOS가 물어서 거절했으면 남은 것은 부르지 않는다.
    private func change(_ next: (String) -> URL?) async {
        (isBusy, trouble) = (true, nil)
        tell()
        for type in system.types() {
            guard let app = next(type) else { continue }
            do { try await system.set(app, for: type) } catch {
                if Self.isRefusal(error) { break }
                NSLog("%@을 여는 앱을 바꾸지 못했다: %@", type, String(describing: error))
                trouble = .some
                continue
            }
            // 답이 온 뒤에 조금 늦게 바뀌기도 한다.
            let wanted = system.identifier(of: app)
            for _ in 0..<20 where opener(of: type) != wanted { try? await Task.sleep(for: .milliseconds(50)) }
            if opener(of: type) != wanted { trouble = .some }
        }
        (now, isBusy) = (read(), false)
        tell()
    }

    /// 사람이 macOS의 물음에서 그만뒀는가. 그것은 실패가 아니다.
    static func isRefusal(_ error: any Error) -> Bool {
        var next: NSError? = error as NSError
        while let own = next {
            if own.domain == NSCocoaErrorDomain && own.code == NSUserCancelledError || own.domain == NSOSStatusErrorDomain && own.code == -128 { return true }
            next = own.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return false
    }
}

/// macOS의 것
@MainActor
final class WorkspaceOpeners: OpenerSystem {
    private let extensions: Set<String> = ["hwp", "hwpx"]

    func types() -> [String] {
        let own = Bundle.main.bundleIdentifier
        return extensions.sorted().flatMap { tag in
            UTType.types(tag: tag, tagClass: .filenameExtension, conformingTo: nil).filter { type in
                // 다른 확장자까지 품은 형식을 바꾸면 그 파일들의 앱까지 바뀐다.
                !type.isDynamic && Set(type.tags[.filenameExtension] ?? []).isSubset(of: extensions) && NSWorkspace.shared.urlsForApplications(toOpen: type).contains { identifier(of: $0) == own }
            }
        }.map(\.identifier)
    }

    func opener(of type: String) -> URL? { UTType(type).flatMap(NSWorkspace.shared.urlForApplication(toOpen:)) }
    func identifier(of app: URL) -> String? { Bundle(url: app)?.bundleIdentifier }
    func app(_ identifier: String) -> URL? { NSWorkspace.shared.urlForApplication(withBundleIdentifier: identifier) }

    func set(_ app: URL, for type: String) async throws {
        guard let type = UTType(type) else { return }
        try await NSWorkspace.shared.setDefaultApplication(at: app, toOpen: type)
    }
}
