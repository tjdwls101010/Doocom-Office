import Foundation

/// 최근에 쓴 문서들. 새것이 앞이다.
///
/// 스스로 적는다. macOS의 목록은 앱의 서명에 묶여 있어, 임시 서명인 두컴은 업데이트할 때마다 비워진다. 서명이 바뀌지 않게 되면 이것을 지우고 시스템의 것을 쓰면 된다.
@MainActor
final class Recents {
    static let changed = Notification.Name("recentsChanged")
    private static let key = "recentDocuments"

    private struct Item: Equatable {
        var file: URL
        /// 옮기거나 이름을 바꾼 것을 따라간다. 두컴이 저장하면 파일이 갈아 끼워져 끊기므로, 저장할 때마다 다시 적힌다.
        var mark: Data?
    }

    private let store: UserDefaults?
    /// 몇 개까지 적는가
    private let limit: () -> Int
    private var items: [Item] { didSet { if items != oldValue { write() } } }

    init(store: UserDefaults?, limit: @escaping () -> Int = { 30 }) {
        (self.store, self.limit) = (store, limit)
        items = (store?.array(forKey: Self.key) as? [[String: Any]] ?? []).compactMap { own in (own["path"] as? String).map { Item(file: URL(filePath: $0), mark: own["mark"] as? Data) } }
    }

    private func write() {
        store?.set(items.map { own in ["path": own.file.path].merging(own.mark.map { ["mark": $0] } ?? [:]) { $1 } as [String: Any] }, forKey: Self.key)
        NotificationCenter.default.post(name: Self.changed, object: self)
    }

    /// 적어 둔 그대로. 디스크에 묻지 않는다.
    var files: [URL] { items.map(\.file) }

    func note(_ file: URL) {
        guard file.isFileURL else { return }
        let rest = items.filter { !Self.isSame($0.file, file) }
        items = Array(([Item(file: file, mark: try? file.bookmarkData(options: .minimalBookmark))] + rest).prefix(limit()))
    }

    func forget(_ files: [URL]) { items.removeAll { own in files.contains { Self.isSame($0, own.file) } } }
    func clear() { items = [] }

    /// 옮긴 것을 찾아 목록을 고친다. 없어진 것은 있던 자리로 남는다.
    @discardableResult
    func find() -> [URL] {
        var seen: [URL] = []
        items = items.compactMap { own in
            var own = own
            if !Self.isThere(own.file), let mark = own.mark, let moved = Self.follow(mark) { own.file = moved }
            // 옮긴 것을 새 자리에서 열어 두 번 적혔을 수 있다.
            guard !seen.contains(where: { Self.isSame($0, own.file) }) else { return nil }
            seen.append(own.file)
            return own
        }
        return files
    }

    /// 이 문서가 지금 있는 자리. 옮긴 것을 찾지 못하면 적어 둔 자리다.
    func find(_ file: URL) -> URL {
        guard !Self.isThere(file), let mark = items.first(where: { Self.isSame($0.file, file) })?.mark else { return file }
        return Self.follow(mark) ?? file
    }

    private static func isThere(_ file: URL) -> Bool { FileManager.default.fileExists(atPath: file.path) }
    /// 한글 이름은 풀어쓴 것과 모아쓴 것이 같은 파일이다.
    private static func isSame(_ one: URL, _ other: URL) -> Bool { one.standardizedFileURL.path.precomposedStringWithCanonicalMapping == other.standardizedFileURL.path.precomposedStringWithCanonicalMapping }

    /// 휴지통에 있는 것은 없어진 것이다. 끊긴 서버를 붙이거나 묻지 않는다.
    private static func follow(_ mark: Data) -> URL? {
        var isStale = false
        guard let own = try? URL(resolvingBookmarkData: mark, options: [.withoutUI, .withoutMounting], bookmarkDataIsStale: &isStale), !own.pathComponents.contains(where: { $0 == ".Trash" || $0 == ".Trashes" }), isThere(own) else { return nil }
        return own
    }
}
