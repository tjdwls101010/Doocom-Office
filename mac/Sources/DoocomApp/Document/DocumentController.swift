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
    var onShow: () -> Void = {}

    override func typeForContents(of url: URL) throws -> String {
        Self.fileExtensions.contains(url.pathExtension.lowercased()) ? Self.type : try super.typeForContents(of: url)
    }

    override func documentClass(forType typeName: String) -> AnyClass? { HancomDocument.self }

    override func displayName(forType typeName: String) -> String? { Self.type }

    /// ⌘N은 빈 문서를 바로 연다. 서식은 첫 화면에서 고른다.
    override func newDocument(_ sender: Any?) { make(.blank) }

    /// 새 문서를 열어 창을 보인다. 형식은 설정을 따른다.
    func make(_ paper: StartView.Paper) { open { try HancomDocument(newDocument: $0, setup: paper.setup) } }

    /// 템플릿으로 시작한 문서를 열고, 채우기 시작할 자리에 초점을 둔다.
    func make(_ template: Template) { (open { try HancomDocument(template, format: $0) }?.windowControllers.first as? DocumentWindowController)?.startFilling() }

    private func open(_ make: (_ format: String) throws -> HancomDocument) -> HancomDocument? {
        do {
            let document = try make(preferences.newDocumentFormat)
            addDocument(document)
            document.makeWindowControllers()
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
