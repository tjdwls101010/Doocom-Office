import AppKit
import DoocomKit

/// 두컴 AI가 앱에 하나씩 갖는 것: 이 Mac에서 찾은 AI들과, 그 AI가 열린 문서에 닿는 자리. 켜기 전에는 아무것도 하지 않는다.
@MainActor
final class AssistCenter {
    /// 찾은 AI가 달라졌다.
    static let changed = Notification.Name("AssistCenterChanged")
    /// 시험은 이 Mac의 폴더와 AI 대신 다른 것을 넣는다.
    static var shared = AssistCenter(folder: URL.applicationSupportDirectory.appending(path: "\(Brand.current.bundleId)/Assistant"))

    /// 앱 묶음 안의 `doocom`. 묶음 없이 돌 때는 앱에 물린 라이브러리와 함께 빌드한 것을 쓴다.
    static var helper: URL = {
        let own = Bundle.main.bundleURL.appending(path: "Contents/Helpers/doocom")
        let library = ProcessInfo.processInfo.environment["DOOCOM_LIB"].map { URL(filePath: $0) } ?? URL(filePath: #filePath).appending(path: "../../../../../target/release/libdoocom_ffi.a").standardized
        let built = library.deletingLastPathComponent().appending(path: "doocom")
        return FileManager.default.isExecutableFile(atPath: own.path) ? own : built
    }()

    /// 화면에 보이는 이름과, 보낸 내용이 가는 곳
    struct Company: Equatable, Sendable {
        /// 사람이 아는 모델의 이름
        let name: String
        /// 이 Mac에 설치하고 로그인하는 프로그램
        let program: String
        let owner: String
        let terms: URL?
        let install: URL?
        /// 보낸 내용을 그 회사가 어떻게 쓰는지. 약관에 적힌 대로다.
        let note: String
    }

    nonisolated static let companies: [String: Company] = [
        "claude": Company(name: "Claude", program: "Claude Code", owner: "Anthropic", terms: URL(string: "https://code.claude.com/docs/en/data-usage"), install: URL(string: "https://code.claude.com/docs/en/setup"), note: "보낸 내용은 Anthropic으로 전송됩니다. 학습에 사용되는지는 Claude 계정의 설정을 따릅니다."),
        "codex": Company(name: "GPT", program: "Codex", owner: "OpenAI", terms: URL(string: "https://openai.com/policies/row-terms-of-use"), install: URL(string: "https://developers.openai.com/codex/cli"), note: "보낸 내용은 OpenAI로 전송됩니다. 학습에 사용되는지는 ChatGPT 계정의 설정을 따릅니다."),
        "agy": Company(name: "Gemini", program: "Antigravity", owner: "Google", terms: URL(string: "https://antigravity.google/terms"), install: URL(string: "https://antigravity.google/download"), note: "보낸 내용은 Google로 전송됩니다. Antigravity 설정에서 끄지 않으면 서비스 개선에 사용됩니다."),
    ]
    nonisolated static let order = ["claude", "codex", "agy"]
    nonisolated static func name(_ kind: String) -> String { companies[kind]?.name ?? kind }

    private let folder: URL
    /// 마지막으로 찾은 것. 아직 찾지 않았으면 비어 있다.
    private(set) var found: AssistAgents? { didSet { if found != oldValue { NotificationCenter.default.post(name: Self.changed, object: self) } } }
    private(set) var isLooking = false
    /// 시험은 이 Mac을 뒤지지 않고 이것을 바꾼다.
    var search: @Sendable ([String: String]) async -> AssistAgents = { await AssistAgents.find(programs: $0) }
    var list: @Sendable (AssistAgent, String, URL) async -> [AssistModel] = { await AssistModel.all(of: $0, path: $1, folder: $2) }
    /// 지금 모델을 묻고 있는 AI들
    private(set) var listing: Set<String> = []
    /// AI마다 마지막으로 목록을 받은 때
    private var listed: [String: Date] = [:]
    let records: AssistRecords
    private var desk: AssistDesk?

    init(folder: URL) { (self.folder, records) = (folder, AssistRecords(folder: folder.appending(path: "Records"))) }

    /// 이 Mac의 AI를 다시 찾는다. 로그인하고 돌아왔을 때도 부른다.
    func look(for preferences: Preferences) {
        guard !isLooking else { return }
        isLooking = true
        NotificationCenter.default.post(name: Self.changed, object: self)
        Task {
            let own = await search(preferences.assistPrograms)
            isLooking = false
            // 로그인을 마치기 전에 앱에 들렀을 수 있다. 셋 다 될 때까지는 돌아올 때마다 다시 본다.
            if let loggingIn, own.agents.allSatisfy({ $0.program == nil || $0.status == .signedIn }) {
                NotificationCenter.default.removeObserver(loggingIn)
                self.loggingIn = nil
            }
            found = own
            NotificationCenter.default.post(name: Self.changed, object: self)
            listModels(for: preferences)
        }
    }

    /// AI마다 모델의 목록을 새로 묻는다. 느린 도구가 셋의 '준비됨'을 늦추지 않게 찾은 뒤에 따로 묻고, 온 것부터 적는다. 묻지 못했으면 앞서 안 것을 그대로 둔다.
    private func listModels(for preferences: Preferences, unless isFresh: (Date) -> Bool = { _ in false }) {
        guard let found else { return }
        for agent in found.agents where agent.program != nil && agent.status != .signedOut && !listing.contains(agent.kind) && listed[agent.kind].map(isFresh) != true {
            listing.insert(agent.kind)
            Task {
                let own = await list(agent, found.path, folder)
                listing.remove(agent.kind)
                // 받지 못했으면 다음에 열 때 다시 묻는다.
                if !own.isEmpty {
                    listed[agent.kind] = Date()
                    if let split = ModelChoices.split(preferences.assistModels[agent.kind], in: own) {
                        if preferences.assistEfforts[agent.kind] == nil { preferences.assistEfforts[agent.kind] = split.effort }
                        preferences.assistModels[agent.kind] = split.model
                    }
                    preferences.assistKnown[agent.kind] = ModelChoices.merge(own, into: preferences.assistKnown[agent.kind] ?? [], chosen: preferences.assistModels[agent.kind])
                }
                NotificationCenter.default.post(name: Self.changed, object: self)
            }
        }
    }

    /// 고르는 화면을 열었다. 마지막으로 물은 지 한 시간이 지났으면 다시 묻는다. 앱을 며칠 켜 두어도 새 모델이 보인다.
    func refreshModels(for preferences: Preferences, now: Date = Date()) {
        listModels(for: preferences) { now.timeIntervalSince($0) < 3600 }
    }

    func choices(_ agent: AssistAgent, _ preferences: Preferences) -> ModelChoices {
        ModelChoices(agent, chosen: preferences.assistModels[agent.kind], wanted: preferences.assistEfforts[agent.kind], known: preferences.assistKnown[agent.kind] ?? [], isAsking: listing.contains(agent.kind))
    }

    private var loggingIn: NSObjectProtocol?

    /// 터미널에서 로그인하게 하고, 앱으로 돌아오면 다시 확인한다.
    func logIn(_ command: String, for preferences: Preferences) {
        Terminal.run(command)
        guard loggingIn == nil else { return }
        loggingIn = NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.look(for: preferences) } }
    }

    /// 시험은 이 Mac을 뒤지지 않고 이것으로 정한다.
    func pretend(_ own: AssistAgents) { found = own }

    func agent(_ kind: String) -> AssistAgent? { found?.agents.first { $0.kind == kind } }

    /// 바로 부탁할 수 있는 것들. 로그인을 모르겠다는 것도 넣는다. 진짜 답은 부탁해 봐야 안다.
    var ready: [AssistAgent] { Self.order.compactMap(agent).filter { $0.program != nil && $0.status != .signedOut } }

    /// 문서 창 하나의 대화를 연다. 처음 부를 때 자리가 생긴다.
    func open(_ hear: @escaping @MainActor @Sendable (AssistEvent) -> Void) throws -> AssistRoom {
        let own = try desk ?? AssistDesk(folder: folder, helper: Self.helper)
        desk = own
        return try AssistRoom(own, hear: hear)
    }

    private var door: TerminalDoor?

    /// 터미널에 여는 문을 설정에 맞춘다. 열지 못했으면 거짓이다.
    @discardableResult
    func fitDoor(_ isOn: Bool) -> Bool {
        guard isOn != (door != nil) else { return true }
        door?.close()
        door = isOn ? try? TerminalDoor(folder: folder) : nil
        return (door != nil) == isOn
    }

    /// 두컴 AI를 껐다. 열려 있던 대화가 모두 닫히면 자리도 사라진다.
    func close() { (desk, found) = (nil, nil) }
}
