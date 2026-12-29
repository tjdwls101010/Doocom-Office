import AppKit

/// 새 판으로 다시 켜려고 앱을 끝내는 일: 저장을 모두 묻고 문서를 닫은 뒤에야 업데이트에 알리고, 바뀐 앱이 그 문서들을 다시 연다.
///
/// 물음이 먼저다. 업데이트에 먼저 알리면 저장 묻기에서 취소해도 거둘 수 없고, 나중에 그냥 꺼도 앱이 다시 켜진다. 닫는 것은 모두에게 답을 들은 뒤다. 하나씩 묻고 닫으면 취소했을 때 앞의 문서는 이미 닫혀, 되돌리기 이력과 저장한 적 없는 문서를 돌려놓을 수 없다.
@MainActor
final class Leaving: NSObject {
    /// 시험은 다른 것을 넣는다.
    static var shared = Leaving(store: .standard)

    private static let key = "reopenAfterUpdate"
    private static let tabsKey = "reopenTabsAfterUpdate"
    private let store: UserDefaults?
    /// 다시 켜려고 닫은 문서들. 닫은 뒤에도 마지막 경로를 알아야 하므로 붙든다.
    private var closed: [NSDocument] = []
    /// 업데이트에 다시 켜라고 했다. 이제 앱이 어떻게 끝나든 다시 켜진다.
    private(set) var willRelaunch = false
    /// 닫기 전에 저장할지 묻는 일
    let asker = CloseAsker(before: "다시 켜기")
    /// 닫을 때의 묶음과 차례. 닫고 나면 알 수 없다.
    private var tabs: [[NSDocument]] = []
    private var selected: [NSDocument] = []
    /// 닫은 문서들을 다 다시 열었다. 업데이트 창이 그 뒤에 가려지지 않게 한다.
    var onBack: () -> Void = {}
    /// 열려 있는 문서들. 시험은 이것을 바꾼다.
    var documents: () -> [NSDocument] = { NSDocumentController.shared.documents }

    init(store: UserDefaults?) {
        self.store = store
        super.init()
        asker.documents = { [weak self] in self?.documents() ?? [] }
    }

    /// 닫아도 된다고 들은 문서들을 닫는다. 이어서 업데이트에 다시 켜라고 한다.
    func close() {
        willRelaunch = true
        closed = documents()
        (tabs, selected) = Self.arranged(closed)
        for own in closed {
            // 곧 앱이 끝난다. 놓기만 하면 AI의 프로세스를 끝내던 스레드가 앱과 함께 사라져 프로세스가 남는다.
            for case let window as DocumentWindowController in own.windowControllers { window.assistant?.close(waits: true) }
            own.close()
        }
    }

    /// 닫은 문서들을 다시 연다. 업데이트가 실패했거나, 앱이 끝나지 않았다. 끝나지 않은 것이면(`stillRelaunches`) 나중에 끌 때 다시 켜지므로 그때 열려 있던 문서를 적는다.
    func putBack(stillRelaunches: Bool = false) {
        willRelaunch = stillRelaunches
        let own = Self.groups(tabs, selected)
        (closed, tabs, selected) = ([], [], [])
        if !own.isEmpty { Self.open(own) { [weak self] in self?.onBack() } }
    }

    /// 앱이 정말 끝난다. 닫은 뒤에 새로 연 문서도 적는다. 저장하지 않고 닫은 새 문서는 열 것이 없다. 다시 켜지지 않을 것이면 적지 않는다.
    func write() {
        guard willRelaunch else { return }
        let now = Self.arranged(documents())
        let groups = Self.groups(tabs + now.0, selected + now.1)
        store?.set(groups.flatMap(\.files).map(\.path), forKey: Self.key)
        store?.set(groups.map { ["files": $0.files.map(\.path), "selected": $0.selected?.path ?? ""] as [String: Any] }, forKey: Self.tabsKey)
    }

    /// 한 윈도우의 탭으로 있던 파일들. 보이던 차례다.
    struct Group: Equatable {
        var files: [URL]
        var selected: URL?
    }

    /// 문서들을 묶음과 차례대로 놓은 것과, 앞에 보이던 문서들
    private static func arranged(_ documents: [NSDocument]) -> ([[NSDocument]], [NSDocument]) {
        var (out, selected, seen): ([[NSDocument]], [NSDocument], Set<ObjectIdentifier>) = ([], [], [])
        for own in documents where !seen.contains(ObjectIdentifier(own)) {
            let window = own.windowControllers.first?.window
            let group = window.map(Tabs.all)?.compactMap { $0.windowController?.document as? NSDocument }.filter { documents.contains($0) } ?? []
            out.append(group.isEmpty ? [own] : group)
            out.last?.forEach { seen.insert(ObjectIdentifier($0)) }
            selected += out.last?.filter { $0.windowControllers.first?.window.map(Tabs.isShown) ?? true } ?? []
        }
        return (out, selected)
    }

    /// 닫은 뒤에도 마지막 경로로 적는다. 같은 파일은 한 번만이다.
    private static func groups(_ tabs: [[NSDocument]], _ selected: [NSDocument]) -> [Group] {
        var seen: Set<URL> = []
        return tabs.compactMap { own in
            let files = own.compactMap(\.fileURL).filter { seen.insert($0).inserted }
            return files.isEmpty ? nil : Group(files: files, selected: own.first(where: selected.contains)?.fileURL)
        }
    }

    /// 다시 켠 앱이 적어 둔 문서들을 연다. 읽으면 바로 지워, 여는 데 실패해도 다음에 또 열지 않는다. AppKit이 되살린 문서는 이미 열려 있어 겹치지 않는다.
    func reopen() {
        guard let files = store?.stringArray(forKey: Self.key) else { return }
        let tabs = store?.array(forKey: Self.tabsKey) as? [[String: Any]]
        for key in [Self.key, Self.tabsKey] { store?.removeObject(forKey: key) }
        let isThere = { (path: String) in FileManager.default.fileExists(atPath: path) }
        // 0.4.1은 파일만 적는다. 그때는 문서마다 윈도우가 하나였다.
        let groups = tabs?.map { Group(files: ($0["files"] as? [String] ?? []).filter(isThere).map { URL(filePath: $0) }, selected: ($0["selected"] as? String).flatMap { $0.isEmpty ? nil : URL(filePath: $0) }) } ?? files.filter(isThere).map { Group(files: [URL(filePath: $0)]) }
        Self.open(groups.filter { !$0.files.isEmpty }) {}
    }

    /// 시험은 문서를 열지 않고 이것을 바꾼다.
    static var open: ([Group], @escaping @MainActor () -> Void) -> Void = { groups, then in
        Task { @MainActor in
            for own in groups { await (NSDocumentController.shared as? DocumentController)?.open(own) }
            then()
        }
    }
}
