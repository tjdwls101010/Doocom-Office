import AppKit
import DoocomKit

/// 연 한글 문서 하나
///
/// 저장은 AppKit의 안전 저장이 아니라 엔진이 한다. 엔진은 다시 읽어 확인하고, 밖에서 바뀐 파일을 덮지 않으며, CLI와 같은 잠금을 쓴다.
@objc(HancomDocument)
@MainActor
final class HancomDocument: NSDocument {
    private(set) var session: EngineSession?

    override class var autosavesInPlace: Bool { false }
    override class var readableTypes: [String] { [] }

    /// 연 형식 그대로 저장할 수 있는가. AppKit은 아니라고 하면 저장 메뉴를 꺼서 ⌘S가 아무 일도 하지 않는다.
    override class func isNativeType(_ type: String) -> Bool { true }

    /// 연 형식 그대로만 저장한다.
    override func writableTypes(for saveOperation: NSDocument.SaveOperationType) -> [String] { fileType.map { [$0] } ?? [] }

    override func fileNameExtension(forType typeName: String, saveOperation: NSDocument.SaveOperationType) -> String? {
        fileURL?.pathExtension
    }

    override nonisolated func read(from url: URL, ofType typeName: String) throws {
        // AppKit은 `canConcurrentlyReadDocuments`가 false면 주 스레드에서 부른다.
        try MainActor.assumeIsolated { session = try EngineSession(opening: url) }
    }

    override func makeWindowControllers() {
        guard let session else { return }
        addWindowController(DocumentWindowController(session: session))
    }

    override func save(
        to url: URL, ofType typeName: String, for operation: NSDocument.SaveOperationType, completionHandler: @escaping (Error?) -> Void
    ) {
        guard let session else { return completionHandler(CocoaError(.fileWriteUnknown)) }
        let target = operation == .saveOperation ? nil : url
        do {
            var result = try session.save(to: target)
            if case .wouldLose(let reason) = result {
                guard ask("저장하면 잃는 것이 있습니다", reason, confirm: "그래도 저장") else {
                    return completionHandler(CocoaError(.userCancelled))
                }
                result = try session.save(to: target, allowingLoss: true)
            }
            if case .savedWithConflict(let reason) = result { ask("다른 프로그램도 이 파일을 저장했습니다", reason, confirm: nil) }
        } catch {
            return completionHandler(error)
        }
        fileURL = url
        fileModificationDate = try? FileManager.default.attributesOfItem(atPath: url.path)[.modificationDate] as? Date
        updateChangeCount(.changeCleared)
        completionHandler(nil)
    }

    /// `confirm`이 없으면 알리기만 한다. 사용자가 `confirm`을 골랐으면 참이다.
    @discardableResult
    private func ask(_ title: String, _ detail: String, confirm: String?) -> Bool {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = detail
        alert.addButton(withTitle: confirm == nil ? "확인" : "취소")
        if let confirm { alert.addButton(withTitle: confirm) }
        return alert.runModal() == .alertSecondButtonReturn
    }
}
