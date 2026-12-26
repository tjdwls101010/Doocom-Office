import Foundation

/// 보관해 둔 대화 하나. 문서의 곳을 가리키던 말은 그때의 쪽 번호로 굳어 있다.
struct AssistRecord: Codable, Equatable, Identifiable {
    struct Turn: Codable, Equatable {
        var ask: String
        var chips: [String] = []
        var answer = ""
        var facts: String?
        /// AI가 읽은 뒤에 고친 곳이 있었다는 말. 그때의 쪽 번호로 굳어 있다.
        var outdated: String?
        var changed = 0
        /// 끝까지 답하지 못했으면 그때 보인 말
        var trouble: String?

        /// 다음 AI에게 줄 답. 문서와 다른 말이나 하다 만 말이 끝난 일로 가지 않게 그때의 사실을 앞에 적는다.
        var recalled: String {
            let fact = trouble ?? (facts == AssistTurn.unchanged ? facts : nil)
            return [fact.map { "(\($0))" }, answer.isEmpty ? nil : answer].compactMap { $0 }.joined(separator: " ")
        }
    }

    var id = UUID()
    /// 이야기한 문서의 경로
    var file: String
    var changed: Date
    var turns: [Turn]

    var title: String { turns.first?.ask.split(whereSeparator: \.isNewline).first.map(String.init) ?? "대화" }
}

/// 이 Mac에만 두는 지난 대화. 대화마다 파일 하나고, 폴더는 이 사용자만 읽는다. 문서의 글이 들어 있으므로 암호 문서의 것은 남기지 않는다.
@MainActor
final class AssistRecords {
    /// 보관하는 것이 달라졌다.
    static let changed = Notification.Name("AssistRecordsChanged")
    static let most = 200

    private let folder: URL
    private var known: [UUID: AssistRecord]?

    init(folder: URL) { self.folder = folder }

    /// 처음 물을 때만 폴더를 읽는다. 두컴 AI를 쓴 적이 없으면 폴더도 없다.
    private var all: [UUID: AssistRecord] {
        if let known { return known }
        let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        // 깨진 것은 지운다. 두면 보이지도 지워지지도 않는 채로 문서의 글이 남는다.
        let own = files.filter { $0.pathExtension == "json" }.compactMap { file -> AssistRecord? in
            guard let data = try? Data(contentsOf: file) else { return nil }
            if let own = try? JSONDecoder().decode(AssistRecord.self, from: data) { return own }
            try? FileManager.default.removeItem(at: file)
            return nil
        }
        let read = Dictionary(own.map { ($0.id, $0) }) { a, _ in a }
        known = read
        return read
    }

    var isEmpty: Bool { all.isEmpty }

    /// 이 문서의 대화들. 새것부터다.
    func of(_ file: URL) -> [AssistRecord] { all.values.filter { $0.file == Self.path(file) }.sorted { $0.changed > $1.changed } }

    /// 다른 길(심볼릭 링크)로 열어도 같은 문서다. 갈리면 암호를 걸 때 지우지 못한다.
    static func path(_ file: URL) -> String { file.resolvingSymlinksInPath().standardizedFileURL.path }

    subscript(_ id: UUID) -> AssistRecord? { all[id] }

    func put(_ own: AssistRecord) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try write(own)
        let old = all.values.sorted { $0.changed > $1.changed }.dropFirst(Self.most)
        remove(old.map(\.id))
        tell()
    }

    private func write(_ own: AssistRecord) throws {
        let place = self.place(own.id)
        try JSONEncoder().encode(own).write(to: place, options: .atomic)
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: place.path)
        _ = all
        known?[own.id] = own
    }

    private func place(_ id: UUID) -> URL { folder.appending(path: "\(id.uuidString).json") }

    func remove(_ ids: [UUID]) {
        guard !ids.isEmpty else { return }
        _ = all
        for id in ids {
            try? FileManager.default.removeItem(at: place(id))
            known?[id] = nil
        }
        tell()
    }

    /// 이 문서의 것을 모두 지운다. 암호를 건 문서의 글이 남지 않게 한다.
    func forget(_ file: URL) { remove(of(file).map(\.id)) }

    /// 앱 안에서 문서의 이름이나 자리를 바꿨다.
    func move(from old: URL, to new: URL) {
        let own = of(old)
        for var one in own {
            one.file = Self.path(new)
            try? write(one)
        }
        if !own.isEmpty { tell() }
    }

    /// 모두 지운 횟수. 열려 있는 대화는 이것을 보고 그 앞의 말을 되살리지 않는다.
    private(set) var timesCleared = 0

    func removeAll() {
        timesCleared += 1
        try? FileManager.default.removeItem(at: folder)
        known = [:]
        tell()
    }

    private func tell() { NotificationCenter.default.post(name: Self.changed, object: self) }
}
