import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 앱이 갑자기 끝나도 고친 것이 남는가. 복구 폴더는 시험마다 따로 만들고, 창은 띄우지 않는다.
@MainActor
@Suite(.serialized)
struct RecoveryTests {
    private let work: URL
    private let store: RecoveryStore

    init() throws {
        work = try temporaryFolder()
        store = RecoveryStore(folder: work.appending(path: "Recovery"), trash: Self.trash(into: work))
    }

    /// 사용자의 휴지통 대신 쓰는 폴더
    private static func trash(into work: URL) -> @Sendable (URL) throws -> Void {
        { url in
            let bin = work.appending(path: "휴지통")
            try FileManager.default.createDirectory(at: bin, withIntermediateDirectories: true)
            try FileManager.default.moveItem(at: url, to: bin.appending(path: url.lastPathComponent))
        }
    }

    private var binned: [URL] { ((try? FileManager.default.contentsOfDirectory(at: work.appending(path: "휴지통"), includingPropertiesForKeys: nil)) ?? []).sorted { $0.path < $1.path } }

    /// 시험용 문서의 사본을 연다. 복구본은 조금만 쉬어도 쓴다.
    private func open(_ name: String = "typing.hwpx", as copy: String = "보고서.hwpx", timing: RecoveryKeeper.Timing = .init(pause: 0.02, limit: 5)) throws -> HancomDocument {
        let url = work.appending(path: copy)
        try FileManager.default.copyItem(at: fixture(name), to: url)
        return try shown(HancomDocument(contentsOf: url, ofType: DocumentController.type), timing)
    }

    private func shown(_ document: HancomDocument, _ timing: RecoveryKeeper.Timing = .init(pause: 0.02, limit: 5)) -> HancomDocument {
        document.recovery = RecoveryKeeper(for: document, slot: document.recovery?.slot ?? store.slot(), timing: timing)
        document.makeWindowControllers()
        return document
    }

    private func type(_ text: String, in document: HancomDocument) throws {
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        controller.pageView.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }

    private func wait(_ limit: TimeInterval = 5, until done: () -> Bool) -> Bool {
        let end = Date(timeIntervalSinceNow: limit)
        while !done(), Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) }
        return done()
    }

    /// 다 쓴 복구본의 폴더들
    private func written() -> [URL] {
        let files = FileManager.default
        let slots = (try? files.contentsOfDirectory(at: store.folder, includingPropertiesForKeys: nil)) ?? []
        return slots.flatMap { slot in ((try? files.contentsOfDirectory(atPath: slot.path)) ?? []).filter { Int($0) != nil }.map { slot.appending(path: $0) } }
    }

    private func isEmpty() -> Bool { ((try? FileManager.default.contentsOfDirectory(atPath: store.folder.path)) ?? []).isEmpty }

    /// 지금 앱이 죽었을 때 다음 앱이 보게 될 것. 살아 있는 앱이 쥔 잠금은 사본을 따라가지 않는다.
    private func afterCrash() throws -> RecoveryStore {
        store.finish()
        let copy = work.appending(path: UUID().uuidString)
        try FileManager.default.copyItem(at: store.folder, to: copy)
        return RecoveryStore(folder: copy, trash: Self.trash(into: work))
    }

    /// 첫 문단의 글. 맨 앞에는 구역 정의가 한 글자로 들어 있다.
    private func first(_ document: HancomDocument) -> String { (document.session?.paragraphs.first?.text ?? "").replacing("\u{FFFC}", with: "") }

    @Test("고치고 쉬면 복구본이 남고, 되살려 저장하면 원본에 들어가고 지워진다")
    func restore() throws {
        let document = try open()
        let url = try #require(document.fileURL)
        let original = try Data(contentsOf: url)
        #expect(isEmpty())
        try type("새 ", in: document)
        #expect(wait { !written().isEmpty })
        #expect(try Data(contentsOf: url) == original, "원본을 건드렸다")
        #expect(store.leftovers().isEmpty, "열려 있는 문서의 것을 되살리겠다고 한다")

        let next = try afterCrash()
        let copy = try #require(next.leftovers().first)
        #expect((copy.info.name, copy.info.original?.path) == ("보고서.hwpx", url.path))
        #expect(abs(copy.info.written.timeIntervalSinceNow) < 10)
        let again = shown(try HancomDocument(recovering: copy))
        #expect(again.isDocumentEdited && first(again) == "새 글자 입력 시험")
        #expect(next.leftovers().isEmpty, "되살린 문서의 것을 다시 묻는다")
        again.save(nil)
        #expect(wait { !again.isDocumentEdited })
        next.finish()
        #expect(try FileManager.default.contentsOfDirectory(atPath: next.folder.path).isEmpty)
        #expect(first(try HancomDocument(contentsOf: url, ofType: DocumentController.type)) == "새 글자 입력 시험")
        document.close()
        again.close()
    }

    @Test("되살린 문서의 '저장 시점과 비교'는 원본 파일과 견준다. 되살린 글과 견주면 바뀐 곳이 없다고 한다")
    func comparing() async throws {
        let document = try open()
        try type("새 ", in: document)
        #expect(wait { !written().isEmpty })
        let again = shown(try HancomDocument(recovering: try #require(try afterCrash().leftovers().first)))
        defer { for own in [document, again] { own.close() } }
        let controller = try #require(again.windowControllers.first as? DocumentWindowController)
        controller.compareWithSaved()
        // 파일은 뒤에서 읽는다.
        for _ in 0..<500 where controller.comparing == nil { try await Task.sleep(for: .milliseconds(10)) }
        #expect(controller.comparing?.name == "‘보고서.hwpx’" && controller.comparing?.report?.spots.count == 1, "\(String(describing: controller.comparing))")
        controller.endComparing()
        // 저장한 뒤에는 그때와 견준다.
        again.save(nil)
        #expect(wait { !again.isDocumentEdited })
        controller.compareWithSaved()
        #expect(controller.comparing?.isFile == false && controller.comparing?.report?.spots.isEmpty == true)
    }

    @Test("저장하거나, 저장하지 않고 닫거나, 되돌리면 복구본이 없다")
    func discard() throws {
        let endings: [(HancomDocument) -> Void] = [{ $0.save(nil) }, { $0.close() }, { ($0.windowControllers.first as? DocumentWindowController)?.pageView.undo(nil) }]
        for (index, end) in endings.enumerated() {
            let document = try open(as: "\(index).hwpx")
            try type("새 ", in: document)
            #expect(wait { !written().isEmpty })
            end(document)
            #expect(wait { isEmpty() }, "\(index)")
            document.close()
        }
        // 쓰라고 맡긴 직후에 닫아도 남지 않는다.
        let document = try open(as: "곧바로.hwpx", timing: .init(pause: 0, limit: 0))
        try type("새 ", in: document)
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.001))
        document.close()
        store.finish()
        #expect(isEmpty())
    }

    @Test("작업 기록에서 지난 때를 보는 동안에도 복구본은 가장 나중 것이고, 닫으려 하면 뒤의 작업이 사라진다고 묻는다")
    func lookingBack() throws {
        // 한참 쉬어야 쓰므로, 복구본이 있으면 떠나기 전에 쓴 것이다.
        let document = try open(timing: .init(pause: 0.3, limit: 5))
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        let session = try #require(document.session)
        NSDocumentController.shared.addDocument(document)
        defer { document.close() }
        try type("하나 ", in: document)
        #expect(wait { !written().isEmpty })
        try session.run([EngineOperation("para.format", ["from": "s1/p1", "to": "s1/p1", "set": ["alignment": "right"]])])
        try type("둘 ", in: document)
        let last = first(document)
        controller.travel(to: 0)
        #expect(!document.isDocumentEdited && first(document) == "글자 입력 시험" && session.history.leftBehind == LeftBehind(lost: 3), "\(session.history)")
        // 쓸 때가 지나도 그대로다.
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.6))
        let copy = try #require(try afterCrash().leftovers().first)
        #expect(first(try HancomDocument(recovering: copy)) == last)

        let old = HancomDocument.askLeaving
        defer { HancomDocument.askLeaving = old }
        var (asked, answer): ([LeftBehind], HancomDocument.LeavingAnswer) = ([], .stay)
        HancomDocument.askLeaving = { asked.append($1); return answer }
        #expect(!closes(document) && asked == [LeftBehind(lost: 3)] && first(document) == "글자 입력 시험")
        // 끝낼 때 AppKit은 고친 문서만 묻는다. 저장한 때를 보고 있으면 고친 문서가 아니다.
        #expect(document.staysBehind() && asked.count == 2)
        answer = .close
        #expect(!document.staysBehind() && asked.count == 3)
        #expect(!document.staysBehind() && asked.count == 3, "같은 것을 두 번 묻는다")
        // 끝내기를 그만두면 다음에 다시 묻는다.
        HancomDocument.keepRequests()
        document.staysBehind()
        #expect(asked.count == 4)
        answer = .goBack
        HancomDocument.keepRequests()
        #expect(!closes(document) && asked.count == 5 && first(document) == last && document.isDocumentEdited)
        // ⌘Z로 돌아간 것은 묻지 않는다.
        document.save(nil)
        #expect(wait { !document.isDocumentEdited })
        try type("셋 ", in: document)
        controller.pageView.undo(nil)
        #expect(closes(document) && asked.count == 5)
    }

    @Test("파일이 보고 있는 때보다 앞서 있으면 파일을 그대로 두고 닫고, 지난 때를 저장하면 뒤의 작업을 복구본으로 남긴다")
    func savingPast() throws {
        let document = try open()
        let url = try #require(document.fileURL)
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        NSDocumentController.shared.addDocument(document)
        defer { document.close() }
        try type("하나 ", in: document)
        let last = first(document)
        document.save(nil)
        #expect(wait { !document.isDocumentEdited } && wait { isEmpty() })
        controller.travel(to: 0)
        let old = HancomDocument.askLeaving
        defer { HancomDocument.askLeaving = old }
        var (asked, answer): ([LeftBehind], HancomDocument.LeavingAnswer) = ([], .close)
        HancomDocument.askLeaving = { asked.append($1); return answer }
        // AppKit의 저장 물음에서 '저장'을 누르면 파일의 글이 사라진다. 그 물음 없이 닫는다.
        #expect(document.isDocumentEdited && closes(document) && asked == [LeftBehind(inFile: 1)])
        #expect(first(try HancomDocument(contentsOf: url, ofType: DocumentController.type)) == last)
        answer = .stay
        HancomDocument.keepRequests()
        // 그사이 다른 프로그램이 파일을 바꿨으면 뒤의 작업은 이제 파일에 없다.
        let saved = try FileManager.default.attributesOfItem(atPath: url.path)[.modificationDate]
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSinceNow: -60)], ofItemAtPath: url.path)
        #expect(document.staysBehind() && asked.last == LeftBehind(lost: 1))
        try FileManager.default.setAttributes([.modificationDate: saved as Any], ofItemAtPath: url.path)
        // 보기만 하는 동안에는 파일에 다 있으므로 복구본이 없다.
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.2))
        store.finish()
        #expect(isEmpty())
        document.save(nil)
        #expect(wait { !document.isDocumentEdited } && wait { !written().isEmpty })
        #expect(controller.session.history.leftBehind == LeftBehind(lost: 1))
        // 지난 때를 보는 동안 옮겨도 되살려 이을 자리가 따라간다.
        let moved = work.appending(path: "옮긴 것.hwpx")
        try FileManager.default.moveItem(at: url, to: moved)
        document.fileURL = moved
        #expect(wait { (try? afterCrash().leftovers().first?.info.original)??.lastPathComponent == "옮긴 것.hwpx" })
        // 되살려 저장하면 원래 자리의 파일이 된다. 우리가 저장해서 바뀐 것을 다른 프로그램이 바꾼 것으로 보지 않는다.
        let again = shown(try HancomDocument(recovering: try #require(try afterCrash().leftovers().first)))
        defer { again.close() }
        #expect(first(again) == last && again.isDocumentEdited)
        again.save(nil)
        #expect(wait { !again.isDocumentEdited })
        #expect(first(try HancomDocument(contentsOf: moved, ofType: DocumentController.type)) == last)
    }

    @Test("⌘Z로 돌아간 채 기록에서 앞으로 가면 복구본은 지금 문서다. 거기서 저장하면 옛것을 남기지 않는다")
    func forward() throws {
        let document = try open()
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        let session = controller.session
        NSDocumentController.shared.addDocument(document)
        defer { document.close() }
        for (index, text) in ["하나 ", "둘 ", "셋 "].enumerated() {
            try type(text, in: document)
            try session.run([EngineOperation("para.format", ["from": "s1/p1", "to": "s1/p1", "set": ["alignment": .string(["right", "left", "center"][index])]])])
        }
        let ids = session.history.steps.map(\.id)
        for _ in 0..<6 { controller.pageView.undo(nil) }
        #expect(!document.isDocumentEdited && wait { isEmpty() })
        controller.travel(to: ids[3])
        let middle = first(document)
        #expect(middle.contains("둘") && !middle.contains("셋") && wait { !written().isEmpty })
        #expect(first(try HancomDocument(recovering: try #require(try afterCrash().leftovers().first))) == middle)
        controller.travel(to: ids[1])
        controller.travel(to: ids[4])
        document.save(nil)
        #expect(wait { !document.isDocumentEdited } && wait { isEmpty() }, "파일보다 옛 글이 복구본으로 남는다")
    }

    @Test("닫으며 버리기로 하고 저장하면 다시 묻지 않고, 다 저장한 문서의 옛 판을 다른 파일로 뽑으면 잃는다고 하지 않는다")
    func askedOnce() throws {
        let document = try open()
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        NSDocumentController.shared.addDocument(document)
        defer { document.close() }
        let old = HancomDocument.askLeaving
        defer { HancomDocument.askLeaving = old }
        var asked = 0
        HancomDocument.askLeaving = { _, _ in asked += 1; return .close }
        try type("하나 ", in: document)
        try controller.session.run([EngineOperation("para.format", ["from": "s1/p1", "to": "s1/p1", "set": ["alignment": "right"]])])
        controller.travel(to: controller.session.history.steps[1].id)
        #expect(!document.staysBehind() && asked == 1)
        document.save(nil)
        #expect(wait { !document.isDocumentEdited } && !document.staysBehind() && asked == 1)
        // 끝까지 저장한 뒤 처음으로 가서 다른 파일로 뽑는다.
        controller.travel(to: controller.session.history.steps[2].id)
        document.save(nil)
        #expect(wait { !document.isDocumentEdited } && wait { isEmpty() })
        controller.travel(to: 0)
        let other = work.appending(path: "옛 판.hwpx")
        document.save(to: other, ofType: DocumentController.type, for: .saveAsOperation) { _ in }
        store.finish()
        #expect(document.fileURL?.lastPathComponent == "옛 판.hwpx" && isEmpty() && !document.staysBehind() && asked == 1)
    }

    @Test("지난 때를 보는 채로 닫을 때의 물음. Return은 잃지 않는 쪽이고 Esc는 취소다")
    func leaving() {
        for (left, titles) in [(LeftBehind(lost: 3), ["마지막 작업으로 가기", "작업을 버리고 닫기", "취소"]), (LeftBehind(lost: 1, inFile: 2), ["마지막 작업으로 가기", "작업을 버리고 닫기", "취소"]), (LeftBehind(inFile: 2), ["파일은 그대로 두고 닫기", "취소"])] {
            let (alert, answers) = HancomDocument.leavingAlert("보고서.hwpx", left)
            #expect(alert.buttons.map(\.title) == titles && alert.buttons.last?.keyEquivalent == "\u{1b}" && answers.last == .stay)
            #expect(alert.informativeText.contains("\(left.lost)개가 사라집니다") == (left.lost > 0))
        }
    }

    /// 닫아도 된다고 하는가. 저장할지 묻는 문서에는 쓰지 않는다.
    private func closes(_ document: HancomDocument) -> Bool {
        let own = Answered()
        document.canClose(withDelegate: own, shouldClose: #selector(Answered.answered(_:shouldClose:info:)), contextInfo: nil)
        #expect(wait { own.said != nil })
        return own.said == true
    }

    private final class Answered: NSObject {
        var said: Bool?
        @objc func answered(_ document: NSDocument, shouldClose: Bool, info: UnsafeMutableRawPointer?) { said = shouldClose }
    }

    @Test("쉬지 않고 고쳐도 정한 때마다 쓴다")
    func periodic() throws {
        let document = try open(timing: .init(pause: 60, limit: 0.2))
        for _ in 0..<60 where written().isEmpty {
            try type("가", in: document)
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
        }
        #expect(!written().isEmpty)
        document.close()
    }

    @Test("글자를 조합하는 동안에도 앞서 친 글은 남고, 조합은 끊기지 않으며, 못 쓴다고 하지 않는다")
    func composing() throws {
        let document = try open()
        document.recovery = RecoveryKeeper(for: document, slot: store.slot(), timing: .init(pause: 0.05, limit: 0.1))
        let window = try #require(document.windowControllers.first as? DocumentWindowController)
        let nowhere = NSRange(location: NSNotFound, length: 0)
        window.pageView.insertText("새 ", replacementRange: nowhere)
        window.pageView.setMarkedText("한", selectedRange: NSRange(location: 1, length: 0), replacementRange: nowhere)
        #expect(wait { !written().isEmpty })
        // 한도의 세 배가 지나도 조합 중이라는 까닭으로 경고하지 않는다.
        _ = wait(0.5) { false }
        #expect(window.pageView.hasMarkedText(), "조합이 끊겼다")
        #expect(window.workspace.banner.isHidden)
        let again = shown(try HancomDocument(recovering: try #require(try afterCrash().leftovers().first)))
        #expect(first(again) == "새 글자 입력 시험")
        document.close()
        again.close()
    }

    @Test("고친 문서를 옮기면 되살려 저장할 자리도 따라가고, 원본이 사라졌으면 저장할 곳을 묻는다")
    func movedFile() throws {
        let document = try open()
        try type("새 ", in: document)
        #expect(wait { !written().isEmpty })
        let moved = work.appending(path: "옮김.hwpx")
        try FileManager.default.moveItem(at: work.appending(path: "보고서.hwpx"), to: moved)
        document.fileURL = moved
        #expect(wait { (try? afterCrash().leftovers().first?.info.original?.lastPathComponent) == "옮김.hwpx" })
        let copy = try #require(try afterCrash().leftovers().first)
        let later = try #require(try afterCrash().leftovers().first)
        let again = shown(try HancomDocument(recovering: copy))
        #expect(again.fileURL == moved)
        again.close()
        // 앱이 꺼진 사이에 옮겼다.
        try FileManager.default.moveItem(at: moved, to: work.appending(path: "또 옮김.hwpx"))
        let lost = shown(try HancomDocument(recovering: later))
        #expect(lost.fileURL == nil && lost.displayName == "옮김.hwpx" && lost.isDocumentEdited)
        lost.close()
        document.close()
    }

    @Test("창이 여럿이면 저마다, 이름 없는 문서도 되살린다")
    func several() throws {
        let named = try open(as: "하나.hwpx")
        try type("하나 ", in: named)
        // 한 번도 저장하지 않은 문서. 앱에 새 문서가 생기기 전이라 원본이 없는 사본에서 연다.
        let slot = store.slot()
        let info = RecoveryInfo(name: "제목 없음", original: nil, written: Date())
        let unnamed = shown(try HancomDocument(recovering: RecoveryCopy(slot: slot, info: info, document: fixture("typing.hwpx"))))
        try type("둘 ", in: unnamed)
        #expect(wait { written().count == 2 })

        let copies = try afterCrash().leftovers()
        #expect(Set(copies.map(\.info.name)) == ["하나.hwpx", "제목 없음"])
        let (asking, showing) = (RecoveryOffer.ask, RecoveryOffer.show)
        defer { (RecoveryOffer.ask, RecoveryOffer.show) = (asking, showing) }
        var titles: [String] = []
        RecoveryOffer.show = { _ in }
        RecoveryOffer.ask = { copies in
            titles = copies.map { RecoveryOffer.title(of: $0) }
            return .restore(copies)
        }
        let restored = RecoveryOffer.present(copies)
        #expect(Set(titles) == ["하나.hwpx — 방금", "제목 없음 — 방금(저장한 적 없음)"])
        #expect(Set(restored.map(first)) == ["하나 글자 입력 시험", "둘 글자 입력 시험"])
        let again = try #require(restored.first { $0.fileURL == nil })
        #expect(again.isDocumentEdited && again.displayName == "제목 없음")
        (restored + [named, unnamed]).forEach { $0.close() }
    }

    /// 되살린 직후에 또 죽으면 AppKit이 같은 파일의 창을 둘 다시 연다. 하나라도 남으면 고치기 전 내용을 되살린 것으로 알고 고치게 된다.
    @Test("되살리면 같은 파일을 연 옛 창은 모두 닫힌다")
    func replacesEveryStaleWindow() throws {
        let document = try open()
        let url = try #require(document.fileURL)
        try type("새 ", in: document)
        #expect(wait { !written().isEmpty })
        let copies = try afterCrash().leftovers()
        document.close()
        let controller = NSDocumentController.shared
        let stale = try (0..<2).map { _ in try shown(HancomDocument(contentsOf: url, ofType: DocumentController.type)) }
        stale.forEach(controller.addDocument)
        let (asking, showing) = (RecoveryOffer.ask, RecoveryOffer.show)
        defer { (RecoveryOffer.ask, RecoveryOffer.show) = (asking, showing) }
        RecoveryOffer.show = { _ in }
        RecoveryOffer.ask = { .restore($0) }
        let restored = RecoveryOffer.present(copies)
        #expect(controller.documents.filter { $0.fileURL == url } == restored)
        #expect(restored.map(first) == ["새 글자 입력 시험"])
        (restored + stale).forEach { $0.close() }
    }

    @Test("휴지통으로 옮기면 고른 것만 이름이 붙은 문서로 휴지통에 가고, 고르지 않은 것은 다시 묻는다")
    func discardsOnlyChosen() throws {
        let documents = [try open(as: "버릴 것.hwpx"), try open(as: "둘 것.hwpx")]
        for document in documents { try type("새 ", in: document) }
        #expect(wait { written().count == 2 })
        let next = try afterCrash()
        let asking = RecoveryOffer.ask
        defer { RecoveryOffer.ask = asking }
        RecoveryOffer.ask = { .discard($0.filter { $0.info.name == "버릴 것.hwpx" }) }
        #expect(RecoveryOffer.present(next.leftovers()).isEmpty)
        next.finish()
        #expect(binned.map(\.lastPathComponent) == ["버릴 것 (복구본).hwpx"])
        // 휴지통에서 꺼내 두 번 누르면 고치던 내용으로 열린다.
        #expect(first(try HancomDocument(contentsOf: try #require(binned.first), ofType: DocumentController.type)) == "새 글자 입력 시험")
        #expect(next.leftovers().map(\.info.name) == ["둘 것.hwpx"])
        documents.forEach { $0.close() }
    }

    @Test("버린 것의 확장자는 이름이 아니라 내용을 따른다")
    func discardedNames() throws {
        for (name, content, expected) in [("보고서.hwp", "locked.hwpx", "보고서 (복구본).hwpx"), ("제목 없음", "typing.hwpx", "제목 없음 (복구본).hwpx"), ("a/b v1.2", "typing.hwpx", "a:b v1.2 (복구본).hwpx")] {
            let slot = store.slot()
            try FileManager.default.createDirectory(at: slot.folder, withIntermediateDirectories: true)
            try slot.discard(RecoveryCopy(slot: slot, info: RecoveryInfo(name: name, original: nil, written: Date()), document: fixture(content)))
            #expect(binned.contains { $0.lastPathComponent == expected }, "\(binned.map(\.lastPathComponent))")
            store.finish()
            #expect(!FileManager.default.fileExists(atPath: slot.folder.path))
        }
    }

    @Test("휴지통으로 보내지 못하면 복구본이 남고 그렇다고 말한다")
    func trashFails() throws {
        let document = try open()
        try type("새 ", in: document)
        #expect(wait { !written().isEmpty })
        let folder = try afterCrash().folder
        let next = RecoveryStore(folder: folder, trash: { _ in throw CocoaError(.featureUnsupported) })
        let (asking, telling) = (RecoveryOffer.ask, RecoveryOffer.reportKept)
        defer { (RecoveryOffer.ask, RecoveryOffer.reportKept) = (asking, telling) }
        var told: [String] = []
        RecoveryOffer.reportKept = { copy, _ in told.append(copy.info.name) }
        RecoveryOffer.ask = { .discard($0) }
        RecoveryOffer.present(next.leftovers())
        #expect(told == ["보고서.hwpx"] && next.leftovers().count == 1)
        document.close()
    }

    @Test("고른 것이 없으면 복구와 휴지통으로 이동이 꺼진다")
    func nothingChosen() throws {
        let copies = (0..<2).map { RecoveryCopy(slot: store.slot(), info: RecoveryInfo(name: "\($0).hwpx", original: nil, written: Date()), document: work) }
        let question = RecoveryQuestion(copies)
        let enabled = { question.alert.buttons.map(\.isEnabled) }
        #expect(question.alert.buttons[1].keyEquivalent == "\u{1b}", "Esc는 잃는 것이 없는 '나중에'다")
        question.boxes[0].press()
        #expect(question.chosen.map(\.info.name) == ["1.hwpx"] && enabled() == [true, true, true])
        question.boxes[1].press()
        #expect(enabled() == [false, true, false])
        question.boxes[1].press()
        #expect(enabled() == [true, true, true])
    }

    @Test("나중에를 고르면 다시 묻고, 버리면 없어진다")
    func answers() throws {
        let document = try open()
        try type("새 ", in: document)
        #expect(wait { !written().isEmpty })
        let next = try afterCrash()
        let asking = RecoveryOffer.ask
        defer { RecoveryOffer.ask = asking }
        RecoveryOffer.ask = { _ in .later }
        RecoveryOffer.present(next.leftovers())
        #expect(next.leftovers().count == 1)
        RecoveryOffer.ask = { .discard($0) }
        RecoveryOffer.present(next.leftovers())
        #expect(next.leftovers().isEmpty)
        document.close()
    }

    @Test("암호 문서의 복구본은 암호를 넣어야 열리고, 취소하면 남는다")
    func locked() throws {
        let asking = HancomDocument.askPassword
        defer { HancomDocument.askPassword = asking }
        HancomDocument.askPassword = { _, _ in "abc123" }
        let document = try open("locked.hwpx")
        try type("비밀 ", in: document)
        #expect(wait { !written().isEmpty })
        let next = try afterCrash()
        let copy = try #require(next.leftovers().first)
        #expect(throws: PasswordNeeded.self) { try EngineSession(opening: copy.document) }
        HancomDocument.askPassword = { _, _ in nil }
        #expect(throws: CocoaError.self) { try HancomDocument(recovering: copy) }
        #expect(FileManager.default.fileExists(atPath: copy.document.path))
        HancomDocument.askPassword = { _, _ in "abc123" }
        let again = shown(try HancomDocument(recovering: copy))
        #expect(first(again).hasPrefix("비밀 "))
        document.close()
        again.close()
    }

    @Test("복구본을 쓰다 죽었으면 앞의 복구본을 준다")
    func torn() throws {
        let document = try open()
        try type("새 ", in: document)
        #expect(wait { !written().isEmpty })
        let next = try afterCrash()
        let slot = try #require(try FileManager.default.contentsOfDirectory(at: next.folder, includingPropertiesForKeys: nil).first)
        for name in ["new", "99"] {
            try FileManager.default.createDirectory(at: slot.appending(path: name), withIntermediateDirectories: false)
            try Data("쓰다 만 것".utf8).write(to: slot.appending(path: "\(name)/document"))
        }
        let copy = try #require(next.leftovers().first)
        #expect(copy.info.name == "보고서.hwpx" && copy.document.deletingLastPathComponent().lastPathComponent == "1")
        document.close()
    }

    @Test("다른 앱이 남은 복구본을 찾는 동안에도 새 자리에 쓰고, 지운 것은 되살리겠다고 하지 않는다")
    func busyNeighbors() throws {
        let session = try EngineSession(opening: fixture("typing.hwpx"))
        let snapshot = try #require(session.snapshot())
        // 앱마다 저장소를 따로 연다. 잠금은 연 것마다 따로라 한 프로세스 안에서도 서로를 막는다.
        let done = Flag()
        let neighbors = DispatchGroup()
        let found = Failures()
        for _ in 0..<4 {
            let other = RecoveryStore(folder: store.folder)
            DispatchQueue.global().async(group: neighbors) { while !done.isSet { other.leftovers().forEach { found.add($0.info.name) } } }
        }
        let failures = Failures()
        for round in 0..<100 {
            let slot = store.slot()
            slot.write(snapshot, RecoveryInfo(name: "\(round)", original: nil, written: Date())) { $0.map(failures.add) }
            slot.remove()
        }
        store.finish()
        done.set()
        neighbors.wait()
        #expect(failures.all.isEmpty, "\(failures.all.count)번 쓰지 못했다: \(failures.all.first ?? "")")
        #expect(found.all.isEmpty, "살아 있는 앱의 것을 가져갔다: \(found.all)")
    }

    @Test("딸린 것을 쓰다 실패하면 쓰다 만 것을 치우고 앞의 복구본은 둔다")
    func halfWritten() throws {
        let session = try EngineSession(opening: fixture("typing.hwpx"))
        let snapshot = try #require(session.snapshot())
        let (slot, failures) = (store.slot(), Failures())
        // 끝없는 때는 JSON으로 적을 수 없어, 문서를 다 쓴 뒤 `info.json`에서 실패한다. 가득 찬 디스크도 같은 자리에서 실패한다.
        for written in [Date(), Date(timeIntervalSinceReferenceDate: .infinity)] {
            slot.write(snapshot, RecoveryInfo(name: "보고서", original: nil, written: written)) { $0.map(failures.add) }
        }
        store.finish()
        #expect(failures.all.count == 1)
        #expect(try FileManager.default.contentsOfDirectory(atPath: slot.folder.path).sorted() == ["1", "lock"])
    }

    @Test("복구본을 쓸 수 없으면 본문 위에 알리고, 다음 일을 해도 그 말이 남는다")
    func unwritable() throws {
        try Data().write(to: store.folder)
        let document = try open()
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        let banner = controller.workspace.banner
        #expect(banner.shown == nil)
        try type("새 ", in: document)
        #expect(wait { banner.shown?.text.contains("복구본을 남기지 못했습니다") == true })
        try type("글 ", in: document)
        controller.perform("char.bold")
        controller.perform("view.zoom.in")
        #expect(first(document) == "새 글 글자 입력 시험")
        #expect(banner.shown?.warning == .noRecoveryCopy)
        // 다시 쓸 수 있게 되면 까닭이 풀린 것이다.
        try FileManager.default.removeItem(at: store.folder)
        try type("또 ", in: document)
        #expect(wait { banner.shown == nil })
        #expect(!written().isEmpty)
        document.close()
    }

    @Test("띠의 지금 저장은 저장하고 띠를 거둔다. 닫으면 저장하지 않고 거둔다")
    func bannerButtons() throws {
        let document = try open()
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        let banner = controller.workspace.banner
        try type("새 ", in: document)
        controller.warn(.recoveredWithLoss, "하나")
        controller.warn(.noRecoveryCopy, "둘")
        #expect(banner.shown?.text == "둘")
        let (window, save) = (try #require(controller.window), try #require(banner.descendant(PushButton.self)))
        #expect(save.title == "지금 저장")
        window.makeFirstResponder(save)
        try #require(banner.descendant(ToolButton.self)).press()
        #expect(banner.shown?.text == "하나" && document.isDocumentEdited, "하나를 닫으면 남은 것이 나온다")
        #expect(window.firstResponder === controller.pageView, "이어서 칠 수 있다")
        // 담지 못한 것은 원본에 남아 있을 수 있다. 그 위에 저장하라고 권하지 않는다.
        #expect(save.title == "다른 이름으로 저장…")
        controller.settle(.recoveredWithLoss)
        controller.warn(.noRecoveryCopy, "둘")
        window.makeFirstResponder(save)
        save.press()
        #expect(window.firstResponder === controller.pageView)
        #expect(wait { !document.isDocumentEdited } && banner.shown == nil)
        document.close()
    }

    @Test("잃은 것이 수백 개여도 띠는 짧고 단추가 보인다")
    func manyLosses() throws {
        let bench = try Bench.shown(size: CGSize(width: 640, height: 420))
        let lost = (1...300).map { "구역 1 문단 \($0)의 2번째 컨트롤: 이 형식에 담지 못한 그림의 효과" }
        let text = RecoveryOffer.lossNotice(lost)
        #expect(text.contains("외 297개") && RecoveryOffer.lossNotice(["하나"]).contains("하나. 원본에는"))
        bench.window.warn(.recoveredWithLoss, lost.joined(separator: ", "))
        bench.settle()
        let (workspace, banner) = (bench.window.workspace, bench.window.workspace.banner)
        #expect(banner.frame.height < 70 && workspace.scroll.frame.height > 80, "\(banner.frame)")
        #expect(Screen.faults(in: banner).filter { !$0.hasPrefix("눌린 글") }.isEmpty, "\(Screen.faults(in: banner))")
        try Screen.shoot(bench.frame, "띠-긴 목록")
    }

    @Test("이름이 아주 길어도 버릴 수 있다", arguments: ["가", "가".decomposedStringWithCanonicalMapping, "a"])
    func longName(letter: String) throws {
        let name = String(repeating: letter, count: 250 / letter.utf16.count)
        let slot = store.slot()
        try FileManager.default.createDirectory(at: slot.folder, withIntermediateDirectories: true)
        try slot.discard(RecoveryCopy(slot: slot, info: RecoveryInfo(name: name + ".hwpx", original: nil, written: Date()), document: fixture("typing.hwpx")))
        #expect(binned.count == 1 && binned[0].lastPathComponent.hasSuffix(" (복구본).hwpx"))
    }

    @Test("저장한 뒤에 앞서 맡긴 복구본이 뒤늦게 실패해도 알리지 않는다")
    func lateFailure() throws {
        let document = try open()
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        // 복구본의 줄을 붙들어 두고, 그사이 저장한다.
        let gate = DispatchSemaphore(value: 0)
        store.queue.async { gate.wait() }
        try type("새 ", in: document)
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.2))
        try Data().write(to: store.folder)
        document.save(nil)
        #expect(wait { !document.isDocumentEdited })
        gate.signal()
        store.finish()
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.1))
        #expect(controller.workspace.banner.shown == nil)
        document.close()
    }

    @Test("띠는 본문을 밀어내고, 좁은 창에서도 글이 잘리지 않는다")
    func bannerLayout() throws {
        for (name, appearance) in Screen.appearances {
            for width in [1240, 640] as [CGFloat] {
                let bench = try Bench.shown(size: CGSize(width: width, height: 500), appearance: appearance)
                let (workspace, before) = (bench.window.workspace, bench.window.workspace.scroll.frame)
                bench.window.warn(.noRecoveryCopy, "갑자기 끝날 때를 대비한 복구본을 남기지 못했습니다. 자주 저장해 주세요. 디스크에 공간이 부족하여 “document”을(를) 저장할 수 없습니다.")
                bench.settle()
                let banner = workspace.banner
                #expect(workspace.scroll.frame.minY == before.minY + banner.frame.height && workspace.scroll.frame.maxY == before.maxY)
                #expect(Screen.faults(in: banner).isEmpty, "\(Screen.faults(in: banner))")
                try Screen.shoot(bench.frame, "띠-\(Int(width))-\(name)")
                bench.window.settle(.noRecoveryCopy)
                bench.settle()
                #expect(workspace.scroll.frame == before)
            }
        }
    }

    @Test("되살릴 문서를 고르는 창에는 이름과 때가 다 보인다")
    func offer() throws {
        let copies = [("2026년 하반기 사업 추진 계획과 예산 집행 현황 보고서(최종 수정본).hwpx", true), ("제목 없음", false)].map { name, saved in
            RecoveryCopy(slot: store.slot(), info: RecoveryInfo(name: name, original: saved ? work.appending(path: name) : nil, written: Date(timeIntervalSinceNow: -300)), document: work)
        }
        #expect(copies.map { RecoveryOffer.title(of: $0) } == ["2026년 하반기 사업 추…최종 수정본).hwpx — 5분 전", "제목 없음 — 5분 전(저장한 적 없음)"])
        let question = RecoveryQuestion(copies)
        let (alert, boxes) = (question.alert, question.boxes)
        #expect(boxes.allSatisfy { $0.state == .on } && alert.buttons.map(\.title) == ["복구", "나중에", "휴지통으로 이동"])
        #expect(alert.buttons[0].keyEquivalent == "\r")
        alert.layout()
        try Screen.shoot(try #require(alert.window.contentView), "앱-복구")
    }

    // MARK: 진짜로 죽이기

    private nonisolated static let crashing = ProcessInfo.processInfo.environment["DOOCOM_TEST_CRASH"].map { URL(filePath: $0) }

    @Test("(다른 프로세스에서 돈다) 죽을 때까지 고치고 복구본 쓰기", .enabled(if: crashing != nil))
    func untilKilled() throws {
        let folder = try #require(Self.crashing)
        let document = try HancomDocument(contentsOf: folder.appending(path: "보고서.hwpx"), ofType: DocumentController.type)
        document.recovery = RecoveryKeeper(for: document, slot: RecoveryStore(folder: folder.appending(path: "Recovery")).slot(), timing: .init(pause: 0, limit: 0))
        document.makeWindowControllers()
        while true {
            try type("가", in: document)
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.002))
        }
    }

    @Test("kill -9로 언제 죽여도 원본은 그대로이고 온전한 복구본이 하나 남는다", .enabled(if: crashing == nil))
    func killed() throws {
        var lengths: [Int] = []
        for round in 0..<5 {
            let folder = work.appending(path: "\(round)")
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
            let url = folder.appending(path: "보고서.hwpx")
            try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
            let store = RecoveryStore(folder: folder.appending(path: "Recovery"))
            let child = Process()
            child.executableURL = Bundle.main.executableURL
            child.arguments = Self.arguments(onlyRunning: "untilKilled")
            child.environment = ProcessInfo.processInfo.environment.merging(["DOOCOM_TEST_CRASH": folder.path]) { $1 }
            (child.standardOutput, child.standardError) = (FileHandle.nullDevice, FileHandle.nullDevice)
            try child.run()
            defer { if child.isRunning { kill(child.processIdentifier, SIGKILL) } }
            let slots = { (try? FileManager.default.contentsOfDirectory(at: store.folder, includingPropertiesForKeys: nil)) ?? [] }
            // 다 쓴 복구본의 이름은 1부터 커진다. 느린 기계에서는 처음 볼 때 이미 3을 넘었을 수 있다.
            let hasCopy = { slots().contains { slot in ((try? FileManager.default.contentsOfDirectory(atPath: slot.path)) ?? []).contains { Int($0) != nil } } }
            try #require(wait(20, until: { hasCopy() || !child.isRunning }) && child.isRunning, "고치는 쪽이 복구본을 쓰지 못했다")
            #expect(store.leftovers().isEmpty, "살아 있는 앱의 것을 되살리겠다고 한다")
            // 기계가 바쁘면 글자 하나를 치는 데도 오래 걸린다. 넉넉히 벌려야 저마다 다른 때에 죽는다.
            Thread.sleep(forTimeInterval: Double(round) * 0.0613)
            kill(child.processIdentifier, SIGKILL)
            child.waitUntilExit()
            #expect(child.terminationReason == .uncaughtSignal && child.terminationStatus == SIGKILL)
            #expect(try Data(contentsOf: url) == Data(contentsOf: fixture("typing.hwpx")))
            let copies = store.leftovers()
            try #require(copies.count == 1)
            let again = try HancomDocument(recovering: copies[0])
            let text = first(again)
            #expect(text.hasSuffix("글자 입력 시험") && text.hasPrefix("가"), "\(text)")
            lengths.append(text.count)
            again.close()
        }
        #expect(Set(lengths).count > 1, "늘 같은 때에 죽였다: \(lengths)")
    }

    /// 이 시험을 돌리는 명령에서 고르는 말만 바꾼다. `swift test`의 도우미가 받는 나머지 인자는 그대로 있어야 한다.
    private static func arguments(onlyRunning name: String) -> [String] {
        var own = Array(CommandLine.arguments.dropFirst())
        while let at = own.firstIndex(of: "--filter") { own.removeSubrange(at...min(at + 1, own.count - 1)) }
        return own + ["--filter", name]
    }
}

/// 여러 스레드에서 적는 글들
private final class Failures: @unchecked Sendable {
    private let lock = NSLock()
    private var own: [String] = []
    func add(_ text: String) { lock.withLock { own.append(text) } }
    var all: [String] { lock.withLock { own } }
}

private final class Flag: @unchecked Sendable {
    private let lock = NSLock()
    private var own = false
    func set() { lock.withLock { own = true } }
    var isSet: Bool { lock.withLock { own } }
}
