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
        if !setup.isEmpty {
            try session.run(setup)
            session.startHere()
        }
        (self.session, savingFormat, fileType) = (session, format, DocumentController.type)
    }

    /// 템플릿으로 시작한 문서. 저장한 적이 없고 고친 것도 없다.
    convenience init(_ template: Template, format: String) throws {
        self.init()
        (session, savingFormat, fileType) = (try EngineSession(newDocument: format, template: template.key), format, DocumentController.type)
        (displayName, suggested) = (template.name, (template.name, nil))
    }

    /// `original`의 지금 내용으로 만든, 저장한 적 없는 문서. 표준 복제는 임시 파일에 저장했다 읽는데, 우리는 저장을 엔진에 맡겨 그 길이 없다.
    private convenience init(duplicating original: HancomDocument, _ session: EngineSession) throws {
        self.init()
        (self.session, savingFormat, fileType) = (try EngineSession(duplicating: session), original.session?.summary?.format ?? original.savingFormat, original.fileType)
        let name = original.fileURL?.deletingPathExtension().lastPathComponent ?? original.displayName ?? "문서"
        displayName = "\(name) 사본"
        // 저장 창도 같은 이름과 원본의 옆자리에서 시작한다.
        suggested = ("\(name) 사본", original.fileURL?.deletingLastPathComponent())
        updateChangeCount(.changeDone)
        recovery?.changed()
    }

    override func duplicate() throws -> NSDocument {
        // 치던 글과 입혀 보던 모양까지 화면에 보이는 대로 복제한다.
        guard let session, settleTyping(), settleTrials() else { throw CocoaError(.userCancelled) }
        let copy = try HancomDocument(duplicating: self, session)
        NSDocumentController.shared.addDocument(copy)
        copy.makeWindowControllers()
        copy.showWindows()
        return copy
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
        if let copy = suggested {
            // 같은 이름을 권하면 막힌 그 파일을 덮게 된다.
            savePanel.nameFieldStringValue = "\(copy.name).\(savingFormat)"
            copy.folder.map { savePanel.directoryURL = $0 }
            suggested = nil
        }
        return true
    }

    /// 화면에서 형식을 부르는 이름. 저장 창과 설정과 문서 정보가 같은 말을 쓴다.
    static let formats = [(key: "hwpx", name: "한글 문서(hwpx)"), (key: "hwp", name: "한글 97-2018 문서(hwp)")]

    func formatPicker(onPick: @escaping (String) -> Void) -> NSView {
        let picker = ChoiceField("형식", Self.formats.map { .init($0.key, $0.name) }) { [weak self] in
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
        // 앱이 꺼진 사이에 원본을 옮겼거나 지웠으면 저장할 곳을 묻게 한다. 옛 자리에 쓰면, 옮긴 파일은 옛 글 그대로인데 저장된 줄 안다.
        let original = copy.info.original.flatMap { FileManager.default.fileExists(atPath: $0.path) ? $0 : nil }
        session = try Self.unlocking(copy.info.name) { try EngineSession(recovering: copy.document, original: original, revision: copy.info.revision, password: $0) }
        (fileType, fileURL, savingFormat) = (DocumentController.type, original, session?.summary?.format ?? savingFormat)
        if original == nil { displayName = copy.info.name }
        recovery = RecoveryKeeper(for: self, slot: copy.slot)
        isRecovered = true
        updateChangeCount(.changeDone)
    }

    /// 복구본에서 되살렸는가. 그러면 연 때의 문서가 파일과 다르다.
    private(set) var isRecovered = false

    /// 밖에서 옮겨진 파일은 AppKit이 다른 스레드에서 바꾸기도 한다.
    override var fileURL: URL? {
        didSet {
            let (old, new) = (oldValue, fileURL)
            Self.later { [weak self] in
                self?.windowControllers.forEach { ($0 as? DocumentWindowController)?.checkFile() }
                guard old != new else { return }
                // 열린 문서의 목록에 새 이름이 나온다.
                self?.windowControllers.forEach { ($0 as? DocumentWindowController)?.scheduleRefresh() }
                self?.recovery?.moved()
                // 이름을 바꾸거나 옮기면 지난 대화가 따라간다. 다른 이름으로 저장했으면 앞의 파일이 그 자리에 있으므로 두고 간다.
                if let old, let new, self?.savedElsewhere != new { AssistCenter.shared.records.move(from: old, to: new) }
                self?.savedElsewhere = nil
            }
        }
    }

    /// 메뉴의 '이름 변경'도 제목을 누른 것과 같다. 제목이 보이지 않으면 macOS의 것을 쓴다.
    override func rename(_ sender: Any?) {
        let shown = windowControllers.compactMap { $0.window as? DocumentWindow }
        if (shown.first(where: \.isKeyWindow) ?? shown.first)?.editTitle() != true { super.rename(sender) }
    }

    /// 다른 이름으로 저장한 자리
    private var savedElsewhere: URL?

    override func showWindows() {
        super.showWindows()
        (NSDocumentController.shared as? DocumentController)?.onShow()
    }

    override func close() {
        recovery?.discard()
        super.close()
    }

    override nonisolated func read(from url: URL, ofType typeName: String) throws {
        // AppKit은 `canConcurrentlyReadDocuments`가 false면 주 스레드에서 부른다.
        try MainActor.assumeIsolated {
            session = try Self.unlocking(url.lastPathComponent) { password in
                do { return try EngineSession(opening: url, password: password) } catch let locked as PasswordNeeded {
                    // 암호를 모르고 그만두어도, 잠긴 문서의 글을 지난 대화에 두지 않는다.
                    Self.followRecords(url, isLocked: true)
                    throw locked
                }
            }
            savingFormat = session?.summary?.format ?? savingFormat
            savedAt = Self.written(url)
            Self.followRecords(url, isLocked: session?.summary?.protection == "password")
        }
    }

    /// 앱 밖에서 옮겨 온 문서면 지난 대화가 따라온다. 앱 밖에서 암호를 걸었으면 앞서 남긴 글을 지운다.
    private static func followRecords(_ url: URL, isLocked: Bool) {
        let records = AssistCenter.shared.records
        guard !records.isEmpty else { return }
        records.adopt(url)
        if isLocked, !records.forget(url) { warn("이 문서의 지난 대화를 지우지 못했습니다", "암호 문서의 글이 지난 대화에 남아 있습니다. 설정 › 두컴 AI에서 모두 지우세요.") }
    }

    /// 이 문서를 마지막으로 읽거나 저장한 때의 파일 시각. `fileModificationDate`는 저장을 시도할 때 밖에서 바뀐 시각으로 맞추므로, 저장하지 못했어도 새 시각이 된다.
    private(set) var savedAt: Date?
    private static func written(_ url: URL) -> Date? { try? FileManager.default.attributesOfItem(atPath: url.path)[.modificationDate] as? Date }

    /// 메뉴는 문서를 바로 부른다. 떠 있는 모양 창이 있으면 그것부터 정하게 한다.
    override func revertToSaved(_ sender: Any?) { if !holdsClosing(before: "되돌리기") { super.revertToSaved(sender) } }

    /// 다시 읽으면 세션이 새것이다. 창은 세션 하나에 묶여 있으므로 함께 새로 만든다.
    override func revert(toContentsOf url: URL, ofType typeName: String) throws {
        try super.revert(toContentsOf: url, ofType: typeName)
        isRecovered = false
        let old = windowControllers
        guard !old.isEmpty else { return }
        makeWindowControllers()
        for own in old {
            // 옛 창에 매달린 대화상자는 주인이 없어진다.
            (own as? DocumentWindowController)?.dialog?.close()
            (own as? DocumentWindowController)?.looks?.close()
            // 옛 창의 부탁은 볼 수도 멈출 수도 없게 된다. 여기서 끝낸다.
            let assistant = (own as? DocumentWindowController)?.assistant
            if assistant?.isWorking == true { (windowControllers.last as? DocumentWindowController)?.say("저장 시점으로 복귀해 하던 요청을 멈췄습니다") }
            assistant?.close()
            // 탭이면 같은 자리의 탭이 된다.
            if let window = own.window, let new = windowControllers.last?.window { Tabs.replace(window, with: new) }
            removeWindowController(own)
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
        to url: URL, ofType typeName: String, for operation: NSDocument.SaveOperationType, completionHandler finish: @escaping (Error?) -> Void
    ) {
        // 취소하거나 실패해도 "저장하는 중"이 남지 않게, 끝나는 길은 모두 여기를 지난다.
        let completionHandler = { [weak self] (error: Error?) in
            self?.endSlowSave(isSaved: error == nil)
            finish(error)
        }
        guard let session else { return completionHandler(CocoaError(.fileWriteUnknown)) }
        // 처음 저장하는 새 문서는 저장할 곳을 엔진도 모른다.
        let target = operation == .saveOperation && fileURL == url ? nil : url
        // 열어 둔 파일을 옮기거나 이름을 바꾸면 AppKit은 `fileURL`을 바꾸지만 엔진은 연 자리를 기억한다. 옛 자리에 쓰면 옮긴 파일은 옛 내용으로 남는다.
        if target == nil { session.follow(url) }
        // 이 자리에 있던 다른 문서의 지난 대화를 먼저 그 문서로 보낸다. 저장한 뒤에는 누구의 것인지 가를 수 없어, 암호 문서를 저장하며 남의 대화까지 지운다.
        AssistCenter.shared.records.adopt(url)
        // 다 저장한 문서의 옛 판을 다른 파일로 뽑는 것이면, 뒤의 작업은 앞의 파일에 그대로 있다.
        let isKeptBehind = fileURL != nil && fileURL != url && leftBehind.lost == 0 && leftBehind.inFile > 0
        tellSlowSave(url)
        // 사람이 물음에 답하는 동안은 세지 않는다.
        func timed(_ save: () throws -> EngineSession.SaveResult) rethrows -> EngineSession.SaveResult {
            let start = ContinuousClock.now
            defer { saveTook = ContinuousClock.now - start }
            return try save()
        }
        do {
            var result = try timed { try session.save(to: target) }
            if case .wouldLose(let losses) = result {
                switch Self.askLoss(.init(title: "저장하면 잃는 것이 있습니다", detail: Wording.forPeople(losses), confirm: target == nil ? "잃고 원본에 저장" : "그래도 저장", offersCopy: target == nil)) {
                case .cancel: return completionHandler(CocoaError(.userCancelled))
                case .saveCopy: return saveElsewhere(completionHandler, tried: target)
                case .accept: result = try timed { try session.save(to: target, allowingLoss: true) }
                }
            }
            if case .savedWithConflict(let reason) = result { Self.warn("다른 프로그램도 이 파일을 저장했습니다", Wording.forPeople(reason)) }
        } catch let blocked as SaveBlocked {
            let title = switch blocked.cause { case .changedOutside: "다른 프로그램이 이 파일을 바꿨습니다"; case .notWritable: "여기에는 저장할 수 없습니다" }
            guard Self.askElsewhere(title, "\(blocked.localizedDescription)\n\n고친 내용은 이 창에 그대로 있습니다.") else { return completionHandler(CocoaError(.userCancelled)) }
            return saveElsewhere(completionHandler, tried: target)
        } catch {
            return completionHandler(error)
        }
        if fileURL != url { savedElsewhere = url }
        fileURL = url
        // 암호를 건 문서의 글이 지난 대화에 남지 않게 한다. 두컴 AI를 꺼 두었어도 앞서 남긴 것이 있을 수 있다.
        if windows.contains(where: \.isLocked) || session.summary?.protection == "password", !AssistCenter.shared.records.forget(url) {
            windows.first?.say("이 문서의 지난 대화를 지우지 못했습니다. 설정 › 두컴 AI에서 모두 지우세요", isUrgent: true)
        }
        AssistCenter.shared.records.remark(url)
        for own in windows { own.assistant?.keep() }
        fileModificationDate = Self.written(url)
        savedAt = fileModificationDate
        updateChangeCount(.changeCleared)
        // 저장을 직접 하므로 '최근 문서'에도 직접 넣는다.
        (NSDocumentController.shared as? DocumentController)?.noteNewRecentDocument(self)
        if isKeptBehind { recovery?.discard() } else { recovery?.saved() }
        // 닫으며 뒤의 작업을 버리기로 하고 저장한 것이면 끝낼 때 다시 묻지 않는다.
        if isKeptBehind || abandoned != nil { abandoned = session.historyVersion }
        for own in windows {
            Warning.allCases.forEach(own.settle)
            // 저장하면 암호와 고친 표시가 달라진다. 다음 일을 기다리지 않고 보인다.
            own.refreshNow()
            own.workspace.sidebar.followHistory()
        }
        completionHandler(nil)
    }

    /// 앞의 저장에 걸린 시간
    private var saveTook: Duration?

    /// 0.5초를 넘길 저장이면 시작하기 전에 말한다. 저장은 주 스레드에서 하므로 하는 동안에는 말할 수 없다. 앞에 걸린 시간으로 짐작하고, 처음이면 파일의 크기로 짐작한다.
    private func tellSlowSave(_ url: URL) {
        let size = (try? (fileURL ?? url).resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
        guard saveTook.map({ $0 > .milliseconds(500) }) ?? (size > 12_000_000) else { return }
        for own in windows {
            own.say("저장하는 중…")
            own.workspace.status.displayIfNeeded()
        }
    }

    private func endSlowSave(isSaved: Bool) { for own in windows where own.workspace.status.message?.text == "저장하는 중…" { own.say(isSaved ? "저장했습니다" : nil) } }

    /// 뒤에서 하고 있는 내보내기. 되돌려 창을 새로 만들어도 이어진다.
    var exporting: ExportJob?

    /// 저장 창이 처음에 보일 이름(확장자 없이)과 자리. 막힌 저장을 다른 곳에 하러 갈 때만 있다. 확장자는 저장 창이 형식을 정한 뒤에 붙인다.
    private(set) var suggested: (name: String, folder: URL?)?

    /// 지금 저장은 그만두고 저장 창을 연다. AppKit이 앞의 저장(창을 닫으며 하던 것일 수도 있다)을 끝낸 다음 차례에 연다.
    ///
    /// `tried`는 저장 창에서 골랐다가 막힌 자리다. 방금 적은 이름이므로 그대로 권한다. 연 파일에 저장하다 막혔으면 `nil`이고, 원본을 덮지 않게 사본의 이름을 권한다.
    private func saveElsewhere(_ finish: (Error?) -> Void, tried: URL?) {
        let folder = (tried ?? fileURL)?.deletingLastPathComponent()
        let isOpen = folder.map { FileManager.default.isWritableFile(atPath: $0.path) } ?? false
        let name = tried?.deletingPathExtension().lastPathComponent ?? fileURL.map { "\($0.deletingPathExtension().lastPathComponent) 사본" } ?? displayName ?? "문서"
        suggested = (name, isOpen ? folder : .documentsDirectory)
        finish(CocoaError(.userCancelled))
        Self.later { Self.openSavePanel(self) }
    }

    /// 지금 하는 일을 마친 다음 차례에, 주 스레드에서 한다. 메뉴나 모달 창이 떠 있어도 돈다.
    private nonisolated static func later(_ work: @escaping @MainActor () -> Void) {
        RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated(work) }
    }

    /// 시험은 창을 띄우지 않고 이것들을 바꾼다.
    static var openSavePanel: (HancomDocument) -> Void = { $0.saveAs(nil) }

    static var askElsewhere: (_ title: String, _ detail: String) -> Bool = { title, detail in
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = (title, detail)
        alert.addButton(withTitle: "다른 이름으로 저장…")
        alert.addButton(withTitle: "취소").keyEquivalent = "\u{1b}"
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// AppKit은 파일의 시각이 달라졌으면 덮어쓸지 먼저 묻고, 덮어쓰겠다고 해도 엔진은 내용이 달라졌으면 거절한다. 물음이 둘이 되지 않게 시각을 맞춰 두고, 내용을 보는 엔진에게 맡긴다.
    override func save(withDelegate delegate: Any?, didSave selector: Selector?, contextInfo: UnsafeMutableRawPointer?) {
        guard settleTyping(), settleTrials() else { return answer(delegate, selector, false, contextInfo) }
        if let now = fileURL.flatMap({ try? FileManager.default.attributesOfItem(atPath: $0.path)[.modificationDate] as? Date }) { fileModificationDate = now }
        // AppKit은 처음 연 이름을 따로 기억하고, 우리가 저장을 직접 하므로 그 기억이 고쳐지지 않는다. 맡기면 다른 이름으로 저장한 뒤로 ⌘S마다 "이름이 바뀌었다"고 묻는다. 휴지통에 든 파일만은 AppKit이 알리게 둔다: 거기 저장하면 비울 때 사라진다.
        guard let fileURL, let fileType, !Self.isTrashed(fileURL) else { return super.save(withDelegate: delegate, didSave: selector, contextInfo: contextInfo) }
        save(to: fileURL, ofType: fileType, for: .saveOperation, delegate: delegate, didSave: selector, contextInfo: contextInfo)
    }

    static func isTrashed(_ file: URL) -> Bool {
        var relation = FileManager.URLRelationship.other
        // 휴지통을 비웠으면 파일이 없어 물을 수 없다. 남은 폴더로 본다.
        var folder = file.deletingLastPathComponent()
        while !FileManager.default.fileExists(atPath: folder.path), folder.pathComponents.count > 1 { folder.deleteLastPathComponent() }
        try? FileManager.default.getRelationship(&relation, of: .trashDirectory, in: [], toItemAt: folder)
        return relation == .contains || relation == .same
    }

    /// 조합 중인 글자뿐이면 엔진에는 고친 것이 없다. AppKit은 고친 문서에만 `canClose`를 부르므로, 끝낼 때 그 글자가 묻지 않고 사라지지 않게 한다.
    override var isDocumentEdited: Bool { super.isDocumentEdited || windows.contains { $0.pageView.hasMarkedText() || NumberField.typing(in: $0.window) != nil } }

    override func runModalSavePanel(for operation: NSDocument.SaveOperationType, delegate: Any?, didSave selector: Selector?, contextInfo: UnsafeMutableRawPointer?) {
        guard settleTyping(), settleTrials() else { return answer(delegate, selector, false, contextInfo) }
        super.runModalSavePanel(for: operation, delegate: delegate, didSave: selector, contextInfo: contextInfo)
    }

    /// 조합 중인 글자와 도구의 칸에 치던 수를 문서에 넣는다. 저장하거나 닫을 때 화면에 보이던 것이 빠지지 않는다. 읽을 수 없는 수를 쳐 두었으면 까닭을 알리고 거짓을 준다.
    private func settleTyping() -> Bool {
        windows.reduce(true) { isSettled, own in
            own.pageView.finishComposing()
            guard !NumberField.commitTyping(in: own.window) else { return isSettled }
            own.say("칸에 친 글이 수가 아니라 앞의 값으로 되돌리고 멈췄습니다. 다시 해 주세요", isUrgent: true)
            return false
        }
    }

    private var windows: [DocumentWindowController] { windowControllers.compactMap { $0 as? DocumentWindowController } }

    /// 떠 있는 모양 창의 것을 받는다. 보이는 대로 저장해야 한다. 받을 수 없는 값이 있으면 거짓이고, 그때는 저장하지 않는다.
    private func settleTrials() -> Bool { windows.allSatisfy { $0.settleTrial() } }

    /// 떠 있는 모양 창이 있으면 앞으로 가져오고 참을 준다.
    func holdsClosing(before what: String = "닫기") -> Bool { windows.contains { $0.holdsClosing(before: what) } }

    /// 여러 문서를 함께 닫거나 새 판으로 다시 켜려 한다. 대화상자나 시트가 열려 있으면 앞으로 가져오고 참을 준다. 그대로 닫으면 치던 값이 말없이 사라진다. 저장을 물은 뒤(`isAsked`)에는 그 시트가 아직 걷히는 중일 수 있어 대화상자만 본다.
    func holdsLeaving(isAsked: Bool, before what: String = "다시 켜기") -> Bool {
        if isAsked, holdsClosing(before: what) { return true }
        guard let own = windows.first(where: { isAsked ? $0.dialog?.isFloating == false : $0.isCovered }) else { return false }
        own.window?.makeKeyAndOrderFront(nil)
        own.say("\(what) 전에 열려 있는 창을 먼저 닫아 주세요", isUrgent: true)
        return true
    }

    /// 어디까지 고쳤는지. 치던 글자까지 넣고 센다.
    var mark: String {
        _ = settleTyping()
        // 기록의 수만 세면 되돌린 것을 모른다. 복귀하면 세션이 새것이다.
        return "\(session.map { "\(ObjectIdentifier($0))" } ?? "") \(session?.historyVersion ?? 0) \(isDocumentEdited)"
    }

    /// 그만두기로 한 요청의 번호. 끝낼 때는 저장할지 묻기 전과 뒤에 두 번 지나므로, 같은 요청을 두 번 묻지 않는다.
    private var dropped: Int?

    /// 두컴 AI가 아직 일하고 있고 사람이 기다리기로 했는가. 템플릿을 열고 메모만 보낸 문서는 고친 것이 없어, 묻지 않으면 요청과 메모가 말없이 사라진다.
    func waitsForAssistant() -> Bool {
        windows.contains { own in
            guard let assistant = own.assistant, assistant.isWorking, let number = assistant.turns.last?.number, number != dropped else { return false }
            own.window?.makeKeyAndOrderFront(nil)
            guard Self.askDropping(displayName) else {
                Self.keepRequests()
                dropped = nil
                return true
            }
            dropped = number
            return false
        }
    }

    /// 시험은 창을 띄우지 않고 이것을 바꾼다. 그만두기로 했으면 참이다.
    static var askDropping: (_ name: String) -> Bool = { name in
        let alert = NSAlert()
        alert.messageText = "두컴 AI가 아직 답하고 있습니다"
        alert.informativeText = "지금 닫으면 이 요청을 그만두고, 결과는 “\(name)” 문서에 들어가지 않습니다."
        alert.addButton(withTitle: "계속 기다리기")
        alert.addButton(withTitle: "요청 그만두고 닫기")
        return alert.runModal() == .alertSecondButtonReturn
    }

    enum LeavingAnswer { case stay, goBack, close }

    /// 작업 기록에서 지난 때를 보는 채로 닫으려 한다. 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var askLeaving: (_ name: String, _ left: LeftBehind) -> LeavingAnswer = { name, left in
        let (alert, answers) = leavingAlert(name, left)
        let index = alert.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
        return answers.indices.contains(index) ? answers[index] : .stay
    }

    /// 창과, 단추마다의 답. Return은 잃지 않는 쪽이다.
    static func leavingAlert(_ name: String, _ left: LeftBehind) -> (NSAlert, [LeavingAnswer]) {
        let alert = NSAlert()
        alert.messageText = "“\(name)”의 이전 시점을 보고 있습니다"
        let choices: [(String, LeavingAnswer)]
        if left.lost > 0 {
            alert.informativeText = "지금 닫으면 그 뒤에 한 작업 \(left.lost)개가 사라집니다. \(left.inFile > 0 ? "파일은 마지막으로 저장한 그대로입니다." : "작업 기록은 문서를 열어 둔 동안에만 있습니다.")"
            choices = [("마지막 작업으로 가기", .goBack), ("작업을 버리고 닫기", .close), ("취소", .stay)]
        } else {
            alert.informativeText = "파일에는 그 뒤의 작업까지 저장되어 있습니다. 이전 시점의 문서로 바꾸려면 취소한 뒤 저장하세요."
            choices = [("파일은 그대로 두고 닫기", .close), ("취소", .stay)]
        }
        for (title, answer) in choices {
            let button = alert.addButton(withTitle: title)
            button.hasDestructiveAction = answer == .close && left.lost > 0
            // AppKit은 시스템 언어로 '취소'인 단추에만 Esc를 준다.
            if answer == .stay { button.keyEquivalent = "\u{1b}" }
        }
        return (alert, choices.map(\.1))
    }

    /// 뒤의 작업을 버리기로 했을 때의 기록. 끝낼 때는 두 번 지나므로, 그 뒤로 달라진 것이 없으면 다시 묻지 않는다.
    private var abandoned: UInt64?

    /// 지난 때를 보는 동안 그 뒤에 있는 것. 파일이 그사이 밖에서 바뀌었거나 없어졌으면, 저장해 둔 것도 파일에 없는 것으로 센다.
    private var leftBehind: LeftBehind {
        guard let own = session?.history.leftBehind, own.inFile > 0 else { return session?.history.leftBehind ?? LeftBehind() }
        return savedAt != nil && fileURL.flatMap(Self.written) == savedAt ? own : LeftBehind(lost: own.lost + own.inFile)
    }

    /// 지난 때를 보는 채로 닫지 않기로 했는가. 지난 때는 저장된 것과 같을 수 있어, 묻지 않으면 고치지 않은 문서로 닫히며 뒤의 작업이 말없이 사라진다.
    @discardableResult
    func staysBehind() -> Bool {
        guard let session, let own = windows.first, abandoned != session.historyVersion else { return false }
        let left = leftBehind
        guard !left.isEmpty else { return false }
        own.window.map(Tabs.select)
        own.window?.makeKeyAndOrderFront(nil)
        switch Self.askLeaving(displayName, left) {
        case .close:
            abandoned = session.historyVersion
            return false
        case .goBack: session.history.steps.last.map { own.travel(to: $0.id) }
        case .stay: break
        }
        Self.keepRequests()
        return true
    }

    override func canClose(withDelegate delegate: Any, shouldClose selector: Selector?, contextInfo: UnsafeMutableRawPointer?) {
        // 조합 중인 글자뿐이면 고치지 않은 문서로 보여, 묻지 않고 닫힌다.
        guard settleTyping(), !holdsClosing(), !staysBehind(), !waitsForAssistant() else { return answer(delegate, selector, false, contextInfo) }
        // 파일이 지금 보는 것보다 앞서 있다. 저장할지 물으면 '저장'이 파일의 뒤 작업을 지운다.
        if leftBehind.inFile > 0 { return answer(delegate, selector, true, contextInfo) }
        // 무슨 문서를 묻는지 보이게 한다. 뒤의 탭에 붙은 시트는 그 탭으로 가기 전에는 보이지 않는다.
        if isDocumentEdited { windows.first?.window.map(Tabs.select) }
        guard dropped != nil || abandoned != nil else { return super.canClose(withDelegate: delegate, shouldClose: selector, contextInfo: contextInfo) }
        // 이어서 저장할지 묻는 창에서 취소하면, 요청이나 뒤의 작업을 버리기로 한 것도 없던 일이다.
        asker = (delegate, selector, contextInfo)
        super.canClose(withDelegate: self, shouldClose: #selector(decided(_:shouldClose:contextInfo:)), contextInfo: nil)
    }

    private var asker: (delegate: Any, selector: Selector?, info: UnsafeMutableRawPointer?)?

    @objc private func decided(_ document: NSDocument, shouldClose: Bool, contextInfo: UnsafeMutableRawPointer?) {
        if !shouldClose {
            Self.keepRequests()
            (dropped, abandoned) = (nil, nil)
        }
        guard let asker else { return }
        self.asker = nil
        answer(asker.delegate, asker.selector, shouldClose, asker.info)
    }

    /// 닫거나 끝내기를 그만뒀다. 다음에 닫을 때 다시 묻는다.
    static func keepRequests() {
        for case let own as HancomDocument in NSDocumentController.shared.documents { (own.dropped, own.abandoned) = (nil, nil) }
    }

    /// 저장하거나 닫을지를 물은 쪽에 답한다. 답하지 않으면 앱을 끝내던 일이 멈춘 채 기다린다.
    private func answer(_ delegate: Any?, _ selector: Selector?, _ does: Bool, _ contextInfo: UnsafeMutableRawPointer?) {
        guard let selector, let delegate = delegate as? NSObject, let method = delegate.method(for: selector) else { return }
        typealias Answer = @convention(c) (NSObject, Selector, NSDocument, Bool, UnsafeMutableRawPointer?) -> Void
        unsafeBitCast(method, to: Answer.self)(delegate, selector, self, does, contextInfo)
    }

    /// 메일에서 바로 연 첨부처럼, 고칠 수는 있지만 그 자리에 저장할 수 없는 파일인가. 저장은 같은 폴더에 쓴 뒤 자리를 바꾸는 것이라 폴더에도 쓸 수 있어야 한다.
    var isFileLocked: Bool {
        // 엔진은 링크가 가리키는 진짜 파일의 폴더에 쓴다.
        guard let file = fileURL?.resolvingSymlinksInPath(), FileManager.default.fileExists(atPath: file.path) else { return false }
        return !FileManager.default.isWritableFile(atPath: file.path) || !FileManager.default.isWritableFile(atPath: file.deletingLastPathComponent().path)
    }

    // MARK: 잃는 것이 있을 때

    struct LossQuestion {
        let title: String
        /// 잃는 것이 한 줄에 하나씩
        let detail: String
        let confirm: String
        /// 원본을 지키는 길이 있는가. 연 파일에 저장할 때만 뜻이 있다.
        var offersCopy = false
    }

    enum LossAnswer { case cancel, saveCopy, accept }

    /// 무엇을 잃는지 보여 주고 고르게 한다. 시험은 창을 띄우지 않고 이것을 바꾼다.
    static var askLoss: (LossQuestion) -> LossAnswer = { question in
        let (alert, answers) = lossAlert(question)
        let index = alert.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
        return answers.indices.contains(index) ? answers[index] : .cancel
    }

    /// 창과, 단추마다의 답
    static func lossAlert(_ question: LossQuestion) -> (NSAlert, [LossAnswer]) {
        let alert = NSAlert()
        alert.messageText = question.title
        // 문서가 크면 목록도 길다. 창이 화면을 넘지 않게 굴려 보게 한다.
        let text = NSTextView(frame: CGRect(x: 0, y: 0, width: 360, height: 140))
        (text.string, text.isEditable, text.font, text.textContainerInset) = (question.detail, false, Typeface.body, NSSize(width: 4, height: 6))
        text.setAccessibilityLabel("잃는 것")
        let scroll = NSScrollView(frame: text.frame)
        (scroll.documentView, scroll.hasVerticalScroller, scroll.borderType) = (text, true, .lineBorder)
        alert.accessoryView = scroll
        // Return은 언제나 잃지 않는 쪽이다.
        let choices: [(String, LossAnswer)] = question.offersCopy ? [("다른 이름으로 저장…", .saveCopy), (question.confirm, .accept), ("취소", .cancel)] : [("취소", .cancel), (question.confirm, .accept)]
        for (title, answer) in choices {
            let button = alert.addButton(withTitle: title)
            button.hasDestructiveAction = answer == .accept
            // AppKit은 시스템 언어로 '취소'인 단추에만 Esc를 준다.
            if answer == .cancel, choices.count > 2 { button.keyEquivalent = "\u{1b}" }
        }
        return (alert, choices.map(\.1))
    }

    static var warn: (_ title: String, _ detail: String) -> Void = { title, detail in
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = (title, detail)
        alert.runModal()
    }
}
