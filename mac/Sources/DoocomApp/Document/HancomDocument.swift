import AppKit
import DesignSystem
import DoocomKit
import UniformTypeIdentifiers

/// 연 한글 문서 하나
///
/// 저장은 AppKit의 안전 저장이 아니라 엔진이 한다. 엔진은 다시 읽어 확인하고, 밖에서 바뀐 파일을 덮지 않으며, CLI와 같은 잠금을 쓴다.
@objc(HancomDocument)
@MainActor
final class HancomDocument: NSDocument {
    private(set) var session: EngineSession?
    /// 저장 창에서 고른 형식(확장자)
    private(set) var savingFormat = "hwpx"

    /// 빈 문서. `setup`은 창을 열기 전에 할 일이다(가로 용지).
    convenience init(newDocument format: String, setup: [EngineOperation]) throws {
        self.init()
        let session = try EngineSession(newDocument: format)
        if !setup.isEmpty { try session.run(setup) }
        (self.session, savingFormat, fileType) = (session, format, DocumentController.type)
    }

    /// 시험은 저장소를 끼운 것으로 바꾼다.
    lazy var recovery = DocumentController.recovery.map { RecoveryKeeper(for: self, slot: $0.slot()) }

    override class var autosavesInPlace: Bool { false }
    override class var readableTypes: [String] { [] }

    /// 연 형식 그대로 저장할 수 있는가. AppKit은 아니라고 하면 저장 메뉴를 꺼서 ⌘S가 아무 일도 하지 않는다.
    override class func isNativeType(_ type: String) -> Bool { true }

    /// 연 형식 그대로만 저장한다.
    override func writableTypes(for saveOperation: NSDocument.SaveOperationType) -> [String] { fileType.map { [$0] } ?? [] }

    override func fileNameExtension(forType typeName: String, saveOperation: NSDocument.SaveOperationType) -> String? {
        // AppKit은 저장 창을 준비하며 주 스레드에서 부른다.
        MainActor.assumeIsolated { savingFormat }
    }

    // MARK: 형식 고르기

    /// AppKit의 형식 칸은 형식의 이름(UTI)으로 고르는데, 이 Mac에 깔린 앱마다 이름이 달라 쓰지 않는다. 확장자로 직접 고른다.
    override var shouldRunSavePanelWithAccessoryView: Bool { false }

    override func prepareSavePanel(_ savePanel: NSSavePanel) -> Bool {
        // 앞서 형식을 바꾸다 취소했으면 지금 파일의 형식에서 다시 시작한다.
        if fileURL != nil, let own = session?.summary?.format { savingFormat = own }
        // 형식을 바꾸면 저장 창의 파일 이름도 따라 바뀐다.
        let use = { [weak savePanel] (format: String) -> Void in savePanel?.allowedContentTypes = [UTType(filenameExtension: format)].compactMap { $0 } }
        savePanel.accessoryView = formatPicker(onPick: use)
        savePanel.isExtensionHidden = false
        use(savingFormat)
        return true
    }

    func formatPicker(onPick: @escaping (String) -> Void) -> NSView {
        let picker = ChoiceField("형식", [.init("hwpx", "한글 문서(hwpx)"), .init("hwp", "한글 97-2018 문서(hwp)")]) { [weak self] in
            self?.savingFormat = $0
            onPick($0)
        }
        picker.show(savingFormat)
        // 배포용 문서는 형식을 바꿀 수 없다.
        picker.isEnabled = session?.state?.editable ?? true
        let holder = row([Label("형식"), picker])
        holder.edgeInsets = NSEdgeInsets(top: 12, left: 20, bottom: 12, right: 20)
        return holder
    }

    /// 복구본에서 되살린다. 고친 상태로 열리고, 저장하면 원래 있던 자리의 파일을 바꾼다.
    convenience init(recovering copy: RecoveryCopy) throws {
        self.init()
        session = try Self.unlocking(copy.info.name) { try EngineSession(recovering: copy.document, original: copy.info.original, revision: copy.info.revision, password: $0) }
        (fileType, fileURL, savingFormat) = (DocumentController.type, copy.info.original, session?.summary?.format ?? savingFormat)
        if copy.info.original == nil { displayName = copy.info.name }
        recovery = RecoveryKeeper(for: self, slot: copy.slot)
        updateChangeCount(.changeDone)
    }

    override func close() {
        recovery?.discard()
        super.close()
    }

    override nonisolated func read(from url: URL, ofType typeName: String) throws {
        // AppKit은 `canConcurrentlyReadDocuments`가 false면 주 스레드에서 부른다.
        try MainActor.assumeIsolated {
            session = try Self.unlocking(url.lastPathComponent) { try EngineSession(opening: url, password: $0) }
            savingFormat = session?.summary?.format ?? savingFormat
        }
    }

    /// 다시 읽으면 세션이 새것이다. 창은 세션 하나에 묶여 있으므로 함께 새로 만든다.
    override func revert(toContentsOf url: URL, ofType typeName: String) throws {
        try super.revert(toContentsOf: url, ofType: typeName)
        let old = windowControllers
        guard !old.isEmpty else { return }
        makeWindowControllers()
        for own in old {
            let wasShown = own.window?.isVisible == true
            removeWindowController(own)
            own.window?.orderOut(nil)
            if wasShown { showWindows() }
        }
        recovery?.discard()
    }

    /// 암호 문서면 열릴 때까지 암호를 묻는다. 취소하면 열지 않는다.
    private static func unlocking(_ name: String, _ open: (_ password: String?) throws -> EngineSession) throws -> EngineSession {
        var password: String?
        while true {
            do {
                return try open(password)
            } catch let locked as PasswordNeeded {
                let title = password == nil ? "암호가 걸린 문서입니다" : "암호가 맞지 않습니다"
                guard let typed = askPassword(title, "“\(name)”의 암호를 넣어 주세요.") else {
                    throw CocoaError(.userCancelled, userInfo: [NSLocalizedFailureReasonErrorKey: locked.reason])
                }
                password = typed
            }
        }
    }

    /// 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var askPassword: (_ title: String, _ detail: String) -> String? = { title, detail in
        let field = NSSecureTextField(frame: NSRect(x: 0, y: 0, width: 240, height: 24))
        field.setAccessibilityLabel("암호")
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = detail
        alert.accessoryView = field
        alert.addButton(withTitle: "열기")
        alert.addButton(withTitle: "취소")
        alert.window.initialFirstResponder = field
        return alert.runModal() == .alertFirstButtonReturn ? field.stringValue : nil
    }

    override func makeWindowControllers() {
        guard let session else { return }
        addWindowController(DocumentWindowController(session: session, preferences: DocumentController.preferences))
    }

    override func save(
        to url: URL, ofType typeName: String, for operation: NSDocument.SaveOperationType, completionHandler: @escaping (Error?) -> Void
    ) {
        guard let session else { return completionHandler(CocoaError(.fileWriteUnknown)) }
        // 처음 저장하는 새 문서는 저장할 곳을 엔진도 모른다.
        let target = operation == .saveOperation && fileURL == url ? nil : url
        // 열어 둔 파일을 옮기거나 이름을 바꾸면 AppKit은 `fileURL`을 바꾸지만 엔진은 연 자리를 기억한다. 옛 자리에 쓰면 옮긴 파일은 옛 내용으로 남는다.
        if target == nil { session.follow(url) }
        do {
            var result = try session.save(to: target)
            if case .wouldLose(let reason) = result {
                guard Self.acceptLoss("저장하면 잃는 것이 있습니다", Wording.forPeople(reason), "그래도 저장") else { return completionHandler(CocoaError(.userCancelled)) }
                result = try session.save(to: target, allowingLoss: true)
            }
            if case .savedWithConflict(let reason) = result { Self.warn("다른 프로그램도 이 파일을 저장했습니다", Wording.forPeople(reason)) }
        } catch {
            return completionHandler(error)
        }
        fileURL = url
        fileModificationDate = try? FileManager.default.attributesOfItem(atPath: url.path)[.modificationDate] as? Date
        updateChangeCount(.changeCleared)
        recovery?.discard()
        windowControllers.forEach { own in Warning.allCases.forEach { (own as? DocumentWindowController)?.settle($0) } }
        completionHandler(nil)
    }

    /// 무엇을 잃는지 보여 주고 고르게 한다. 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var acceptLoss: (_ title: String, _ detail: String, _ confirm: String) -> Bool = { title, detail, confirm in
        let alert = NSAlert()
        alert.messageText = title
        // 문서가 크면 목록도 길다. 창이 화면을 넘지 않게 굴려 보게 한다.
        let text = NSTextView(frame: CGRect(x: 0, y: 0, width: 360, height: 140))
        (text.string, text.isEditable, text.font, text.textContainerInset) = (detail, false, Typeface.body, NSSize(width: 4, height: 6))
        text.setAccessibilityLabel("잃는 것")
        let scroll = NSScrollView(frame: text.frame)
        (scroll.documentView, scroll.hasVerticalScroller, scroll.borderType) = (text, true, .lineBorder)
        alert.accessoryView = scroll
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: confirm)
        return alert.runModal() == .alertSecondButtonReturn
    }

    private static func warn(_ title: String, _ detail: String) {
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = (title, detail)
        alert.runModal()
    }
}
