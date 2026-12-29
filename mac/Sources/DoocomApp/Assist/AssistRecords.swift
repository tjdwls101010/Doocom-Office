import Foundation

/// 보관해 둔 대화 하나. 문서의 곳을 가리키던 말은 그때의 쪽 번호로 굳어 있다.
struct AssistRecord: Codable, Equatable, Identifiable {
    struct Turn: Codable, Equatable {
        var ask: String
        var chips: [String] = []
        /// AI가 읽은, 폴더의 파일들. 0.4까지 남긴 것에는 없다.
        var read: [String]?
        var answer = ""
        var facts: String?
        /// AI가 읽은 뒤에 고친 곳이 있었다는 말. 그때의 쪽 번호로 굳어 있다.
        var outdated: String?
        var changed = 0
        /// 끝까지 답하지 못했으면 그때 보인 말
        var trouble: String?

        /// `facts`를 지금의 말로. 0.5.0까지 남긴 대화에는 바꾸기 전의 말이 적혀 있고, 이 말은 문구로 알아본다.
        var told: String? { facts == "문서는 바뀌지 않았습니다" ? AssistTurn.unchanged : facts }

        /// 다음 AI에게 줄 답. 문서와 다른 말이나 하다 만 말이 끝난 일로 가지 않게 그때의 사실을 앞에 적는다.
        var recalled: String {
            let fact = trouble ?? (told == AssistTurn.unchanged ? told : nil)
            return [fact.map { "(\($0))" }, answer.isEmpty ? nil : answer].compactMap { $0 }.joined(separator: " ")
        }
    }

    var id = UUID()
    /// 이야기한 문서의 경로
    var file: String
    var changed: Date
    var turns: [Turn]
    /// 앱 밖에서 옮기거나 이름을 바꿔도 파일을 찾는 표. 0.4.0까지 남긴 것에는 없다. 읽지 못한 기록은 지우므로 꼭 없어도 되게 둔다.
    var bookmark: Data?
    /// 파일의 번호(inode). 원본을 옮기고 그 자리에 다른 파일을 두면 위의 표는 자리를 따라가 다른 파일을 가리킨다. 저장하면 새 번호가 된다.
    var node: UInt64?

    /// 문서의 이름
    var document: String { (file as NSString).lastPathComponent }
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
        // 깨진 것은 지운다. 두면 보이지도 지워지지도 않는 채로 문서의 글이 남는다.
        let own = files().compactMap { file -> AssistRecord? in
            guard let data = try? Data(contentsOf: file) else { return nil }
            if let own = try? JSONDecoder().decode(AssistRecord.self, from: data) { return own }
            try? FileManager.default.removeItem(at: file)
            return nil
        }
        let read = Dictionary(own.map { ($0.id, $0) }) { a, _ in a }
        known = read
        return read
    }

    private func files() -> [URL] { ((try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []).filter { $0.pathExtension == "json" } }

    var isEmpty: Bool { all.isEmpty }
    var count: Int { all.count }

    /// 모든 문서의 대화. 새것부터다.
    var everything: [AssistRecord] { all.values.sorted { $0.changed > $1.changed } }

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
        var own = own
        if let mark = Self.mark(own.file) { (own.bookmark, own.node) = (mark, Self.node(own.file)) }
        let place = self.place(own.id)
        try JSONEncoder().encode(own).write(to: place, options: .atomic)
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: place.path)
        _ = all
        known?[own.id] = own
    }

    private func place(_ id: UUID) -> URL { folder.appending(path: "\(id.uuidString).json") }

    /// 모두 지웠으면 참이다. 파일을 지우지 못한 것은 목록에도 남긴다. 지운 것으로 보이면 다음에 켤 때 돌아와 있다.
    @discardableResult
    func remove(_ ids: [UUID]) -> Bool {
        guard !ids.isEmpty else { return true }
        _ = all
        let left = ids.filter { !erase(place($0)) }
        for id in ids where !left.contains(id) { known?[id] = nil }
        tell()
        return left.isEmpty
    }

    /// 처음부터 없던 것은 지운 것과 같다. 폴더에 쓸 수 없어 지우지 못하면 안의 글이라도 비운다. 빈 것은 다음에 읽을 때 깨진 것으로 지운다.
    private func erase(_ url: URL) -> Bool {
        do { try FileManager.default.removeItem(at: url) } catch let error as CocoaError where error.code == .fileNoSuchFile { return true } catch {
            guard url.pathExtension == "json", let own = try? FileHandle(forWritingTo: url) else { return false }
            defer { try? own.close() }
            return (try? own.truncate(atOffset: 0)) != nil
        }
        return true
    }

    /// 이 문서의 것을 모두 지운다. 암호를 건 문서의 글이 남지 않게 한다.
    @discardableResult
    func forget(_ file: URL) -> Bool { remove(of(file).map(\.id)) }

    private static func mark(_ file: String) -> Data? { try? URL(filePath: file).bookmarkData(options: .minimalBookmark) }

    /// 문서를 저장했다. 저장은 파일을 새것으로 바꿔 놓으므로 표도 새로 적는다. 저장하기 전에 `adopt`를 불러, 이 자리에 있던 다른 문서의 것을 먼저 보내 두어야 한다.
    func remark(_ file: URL) { for own in of(file) { try? write(own) } }

    private static func node(_ file: String) -> UInt64? {
        var own = stat()
        return stat(file, &own) == 0 ? UInt64(own.st_ino) : nil
    }

    /// 이 번호의 파일이 지금 있는 곳. 번호는 디스크마다의 것이라, 적힌 자리가 있던 디스크에서 본다. 다른 앱이 저장하며 옛 파일을 다른 확장자나 숨은 폴더에 남긴 것은 문서가 아니다. 같은 폴더에 `.hwpx`로 남기면 원본을 옮긴 것과 가를 수 없다.
    private static func place(of node: UInt64, near file: String) -> URL? {
        var folder = URL(filePath: file).deletingLastPathComponent()
        var own = stat()
        while stat(folder.path, &own) != 0, folder.pathComponents.count > 1 { folder.deleteLastPathComponent() }
        let opened = open("/.vol/\(own.st_dev)/\(node)", O_EVTONLY)
        guard opened >= 0 else { return nil }
        defer { Darwin.close(opened) }
        var path = [CChar](repeating: 0, count: Int(PATH_MAX))
        guard fcntl(opened, F_GETPATH, &path) == 0 else { return nil }
        let url = URL(filePath: String(cString: path))
        return DocumentController.fileExtensions.contains(url.pathExtension.lowercased()) && !url.pathComponents.contains { $0.hasPrefix(".") } ? url : nil
    }

    /// 이 대화를 나눈 파일이 지금 있는 곳. 버린 것은 찾지 않는다.
    private static func find(_ own: AssistRecord) -> URL? {
        // 적힌 자리에 그대로 있다. 같은 파일에 이름이 둘(하드 링크)이어도 이 이름의 것이다.
        if let node = own.node, node == Self.node(own.file) { return URL(filePath: own.file) }
        var isStale = false
        let marked = { own.bookmark.flatMap { try? URL(resolvingBookmarkData: $0, options: [.withoutUI, .withoutMounting], bookmarkDataIsStale: &isStale) } }
        guard let url = own.node.flatMap({ place(of: $0, near: own.file) }) ?? marked() else { return nil }
        return HancomDocument.isTrashed(url) || !FileManager.default.fileExists(atPath: url.path) ? nil : url
    }

    /// 이 자리의 대화 가운데 문서가 다른 곳으로 간 것을 그리로 보낸다. 남은 자리에 다른 문서가 들어와도 섞이지 않는다.
    private func release(_ path: String) {
        let own = all.values.filter { $0.file == path }
        let found = own.compactMap { one in Self.find(one).map { (one, Self.path($0)) } }.filter { $0.1 != path }
        for (var one, new) in found {
            one.file = new
            try? write(one)
        }
        // 표가 없는 옛 기록은 파일이 사라졌을 때만 함께 간다. 표가 있는데 찾지 못한 것은 지운 문서의 것이다.
        if let new = found.first?.1, !FileManager.default.fileExists(atPath: path) {
            for var one in own where one.bookmark == nil && one.node == nil {
                one.file = new
                try? write(one)
            }
        }
        if !found.isEmpty { tell() }
    }

    /// 이 대화의 문서. 앱 밖에서 옮겼으면 따라가 새 자리의 것으로 고친다.
    func document(of own: AssistRecord) -> URL? {
        release(own.file)
        let now = URL(filePath: (all[own.id] ?? own).file)
        return FileManager.default.fileExists(atPath: now.path) ? now : nil
    }

    /// 이 문서를 열었다. 앱 밖에서 옮겨 온 것이면 그 대화들이 따라오고, 이 자리에 있던 다른 문서의 것은 그 문서로 간다.
    func adopt(_ file: URL) {
        let path = Self.path(file)
        release(path)
        for own in Set(everything.map(\.file)) where own != path && all.values.contains(where: { $0.file == own && Self.find($0).map(Self.path) == path }) { release(own) }
        // 0.4.0까지 남긴 것에는 표가 없다. 지금 적어 두지 않으면 열어 보기만 한 문서를 옮겼을 때 찾지 못한다.
        for own in of(file) where own.bookmark == nil && own.node == nil { try? write(own) }
    }

    /// 앱 안에서 문서의 이름이나 자리를 바꿨다.
    func move(from old: URL, to new: URL) {
        let (from, to) = (Self.path(old), Self.path(new))
        let own = of(old)
        for var one in own {
            // 이 자리에 있던 다른 문서의 것은 데려가지 않는다.
            one.file = Self.find(one).map(Self.path).flatMap { $0 == from ? nil : $0 } ?? to
            try? write(one)
        }
        if !own.isEmpty { tell() }
    }

    /// 모두 지운 횟수. 열려 있는 대화는 이것을 보고 그 앞의 말을 되살리지 않는다.
    private(set) var timesCleared = 0

    /// 다 지웠으면 참이다. 못 지운 것이 있으면 폴더를 다시 읽어 남은 것을 보인다.
    @discardableResult
    func removeAll() -> Bool {
        timesCleared += 1
        let isGone = erase(folder) || eraseEach()
        known = isGone ? [:] : nil
        tell()
        return isGone
    }

    /// 폴더째 지우지 못했으면 하나씩이라도 지운다. 하나를 지우지 못해도 나머지는 지운다. 무엇이 있는지 볼 수 없으면 지웠다고 하지 않는다.
    private func eraseEach() -> Bool {
        guard let all = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) else { return false }
        return all.filter { $0.pathExtension == "json" && !erase($0) }.isEmpty
    }

    private func tell() { NotificationCenter.default.post(name: Self.changed, object: self) }
}
