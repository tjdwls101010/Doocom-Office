import AppKit
import DoocomKit

/// hwp와 hwpx는 확장자로 알아본다.
///
/// 형식의 이름(UTI)은 그 Mac에 먼저 깔린 앱이 정한다. 한컴 뷰어가 있으면 한컴의 이름이, 다른 앱이 있으면 그 앱의 이름이 붙어서 우리가 적어 둔 이름과 맞지 않는다.
@MainActor
final class DocumentController: NSDocumentController {
    static let fileExtensions = ["hwpx", "hwp"]
    static let type = "한글 문서"

    /// 문서는 AppKit이 만들어 설정을 건네줄 수 없으므로, 앱에 하나인 이 관리자에게서 받는다. 시험에서는 이 Mac의 설정을 쓰지 않는다.
    static var preferences: Preferences { (shared as? DocumentController)?.preferences ?? Preferences(store: nil) }
    private let preferences = Preferences(store: .standard)

    /// 복구본을 두는 곳. 시험에서는 이 Mac의 폴더를 쓰지 않는다.
    static var recovery: RecoveryStore? { (shared as? DocumentController)?.recoveryStore }
    private let recoveryStore = RecoveryStore(folder: URL.applicationSupportDirectory.appending(path: "\(Brand.current.bundleId)/Recovery"))

    /// 문서의 창이 실제로 나타났다. 첫 화면은 이때 닫힌다. 여는 창에서 취소했거나 열지 못했으면 그대로 남아 있어야 한다.
    static var onShow: () -> Void = {}

    override func typeForContents(of url: URL) throws -> String {
        Self.fileExtensions.contains(url.pathExtension.lowercased()) ? Self.type : try super.typeForContents(of: url)
    }

    override func documentClass(forType typeName: String) -> AnyClass? { HancomDocument.self }

    override func displayName(forType typeName: String) -> String? { Self.type }

    /// ⌘N은 빈 문서를 바로 연다. 서식은 첫 화면에서 고른다.
    override func newDocument(_ sender: Any?) { make(.blank) }

    /// 새 문서를 열어 창을 보인다. 형식은 설정을 따른다.
    func make(_ paper: StartView.Paper) { _ = open { try HancomDocument(newDocument: $0, setup: paper.setup) } }

    /// 설정과 상관없이 이 윈도우의 새 탭으로 연다.
    func make(_ paper: StartView.Paper, beside window: NSWindow) { _ = open(beside: window) { try HancomDocument(newDocument: $0, setup: paper.setup) } }

    /// 템플릿으로 시작한 문서를 열고, 채우기 시작할 자리에 초점을 둔다.
    func make(_ template: Template) { (open { try HancomDocument(template, format: $0) }?.windowControllers.first as? DocumentWindowController)?.startFilling() }

    /// 고른 차례대로 연다. AppKit에 맡기면 마지막 파일부터 열어 탭의 차례가 섞인다. 하나를 열지 못해도 나머지는 연다.
    func open(_ files: [URL]) async {
        for url in files { do { _ = try await openDocument(withContentsOf: url, display: true) } catch { if (error as? CocoaError)?.code != .userCancelled { presentError(error) } } }
    }

    override func openDocument(_ sender: Any?) { beginOpenPanel { [weak self] files in Task { @MainActor in await self?.open(files ?? []) } } }

    /// 적어 둔 묶음과 차례대로 연다. macOS가 되살려 이미 열려 있는 문서는 그 자리에 두고, 나머지를 그 옆에 넣는다.
    func open(_ group: Leaving.Group) async {
        // 이미 열려 있는 것이 자리의 기준이다. 그 앞의 것은 앞에, 뒤의 것은 뒤에 넣는다.
        var last = group.files.lazy.compactMap { self.document(for: $0)?.windowControllers.first?.window }.first
        let anchor = last
        var isPast = false
        var selected: NSWindow?
        for url in group.files {
            let known = document(for: url)
            do {
                let own = try await openDocument(withContentsOf: url, display: false).0
                if own.windowControllers.isEmpty { own.makeWindowControllers() }
                guard let controller = own.windowControllers.first as? DocumentWindowController, let window = controller.window else { continue }
                if known == nil {
                    controller.isPlaced = true
                    if let last { last === anchor && !isPast ? Tabs.insert(window, at: Tabs.all(with: last).firstIndex(of: last) ?? 0, with: last) : Tabs.insert(window, after: last) } else { own.showWindows() }
                }
                if window === anchor { isPast = true }
                if anchor == nil || isPast { last = window }
                if url == group.selected, known == nil || Tabs.isShown(window) { selected = window }
            } catch { if (error as? CocoaError)?.code != .userCancelled { presentError(error) } }
        }
        selected.map(Tabs.select)
    }

    private func open(beside window: NSWindow? = nil, _ make: (_ format: String) throws -> HancomDocument) -> HancomDocument? {
        do {
            let document = try make(preferences.newDocumentFormat)
            addDocument(document)
            document.makeWindowControllers()
            if let window, let new = document.windowControllers.first?.window { Tabs.insert(new, after: window) }
            document.showWindows()
            return document
        } catch {
            presentError(error)
            return nil
        }
    }

    override func beginOpenPanel(_ openPanel: NSOpenPanel, forTypes inTypes: [String]?) async -> Int {
        openPanel.allowedContentTypes = Self.fileExtensions.compactMap { .init(filenameExtension: $0) }
        return await super.beginOpenPanel(openPanel, forTypes: nil)
    }
}
