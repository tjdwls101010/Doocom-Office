import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 메뉴와 단축키가 부르는 길로 만들고 저장하고 내보낸다. 엔진의 저장은 엔진의 시험이 본다.
@MainActor
@Suite(.serialized)
struct SavingTests {
    private func open() throws -> (HancomDocument, URL) {
        let url = try temporaryFolder().appending(path: "저장.hwpx")
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
        let document = try HancomDocument(contentsOf: url, ofType: "한글 문서")
        document.makeWindowControllers()
        return (document, url)
    }

    private func window(_ document: HancomDocument) throws -> DocumentWindowController { try #require(document.windowControllers.first as? DocumentWindowController) }

    private func type(_ text: String, in document: HancomDocument) throws {
        try window(document).pageView.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }

    /// 저장 창이 고른 자리를 준 뒤에 AppKit이 부르는 것
    private func save(_ document: HancomDocument, to url: URL, _ operation: NSDocument.SaveOperationType = .saveAsOperation) -> Error? {
        var result: Error??
        document.save(to: url, ofType: "한글 문서", for: operation) { result = $0 }
        return result ?? CocoaError(.fileWriteUnknown)
    }

    private func wait(until done: () -> Bool) {
        let limit = Date(timeIntervalSinceNow: 5)
        while !done(), Date() < limit { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }
    }

    @Test func 고친_문서는_저장_메뉴로_저장된다() throws {
        let (document, url) = try open()
        let before = try Data(contentsOf: url)
        let item = NSMenuItem(title: "저장", action: #selector(NSDocument.save(_:)), keyEquivalent: "s")
        try type("새 글", in: document)
        #expect(document.isDocumentEdited)
        #expect(document.validateUserInterfaceItem(item), "고친 문서에서 저장 메뉴가 꺼져 있다")
        document.save(nil)
        wait { !document.isDocumentEdited }
        #expect(!document.isDocumentEdited)
        #expect(try Data(contentsOf: url) != before, "파일이 그대로다")
        document.close()
    }

    /// 열어 둔 파일의 이름을 바꾸거나 옮기면 AppKit이 `fileURL`을 따라 바꾼다. 저장도 따라가야 한다. 옛 자리에 쓰면 옮긴 파일은 옛 내용으로 남고, 사용자는 저장된 줄 안다.
    @Test func 열어_둔_파일을_옮기면_옮긴_파일에_저장한다() throws {
        let (document, url) = try open()
        let moved = url.deletingLastPathComponent().appending(path: "보고서_최종.hwpx")
        let before = try Data(contentsOf: url)
        try FileManager.default.moveItem(at: url, to: moved)
        document.fileURL = moved
        try type("새 글", in: document)
        #expect(save(document, to: moved, .saveOperation) == nil)
        #expect(!FileManager.default.fileExists(atPath: url.path), "옛 자리에 파일이 다시 생겼다")
        #expect(try Data(contentsOf: moved) != before)
        #expect(try EngineSession(opening: moved).paragraphText.contains("새 글"))
        // 옮긴 뒤에 다른 프로그램이 그 파일을 바꿨으면 덮지 않는다.
        try before.write(to: moved)
        try type("또", in: document)
        let asking = HancomDocument.askElsewhere
        defer { HancomDocument.askElsewhere = asking }
        var asked = 0
        HancomDocument.askElsewhere = { _, _ in asked += 1; return false }
        #expect(save(document, to: moved, .saveOperation) != nil && asked == 1)
        #expect(try Data(contentsOf: moved) == before)
        document.close()
    }

    /// 밖에서 바뀐 파일을 AppKit이 다시 읽으면(복귀) 문서는 새 세션을 갖는다. 창이 옛 세션을 계속 고치면 저장은 화면에 없는 것을 적는다.
    @Test func 다시_읽으면_창도_새_내용을_보인다() throws {
        let (document, url) = try open()
        try type("버릴 글", in: document)
        try document.revert(toContentsOf: url, ofType: "한글 문서")
        #expect(document.windowControllers.count == 1)
        #expect(try window(document).session === document.session)
        try type("새 글", in: document)
        #expect(save(document, to: url, .saveOperation) == nil)
        let text = try EngineSession(opening: url).paragraphText
        #expect(text.contains("새 글") && !text.contains("버릴 글"), "\(text)")
        document.close()
    }

    @Test(arguments: ["hwpx", "hwp"]) func 새_문서를_만들어_저장하고_다시_연다(format: String) throws {
        let document = try HancomDocument(newDocument: format, setup: StartView.Paper.landscape.setup)
        document.makeWindowControllers()
        #expect(document.session?.paper(ofPage: 0)?.width == 841.88, "가로 용지")
        #expect(document.savingFormat == format && document.fileURL == nil)
        try type("처음 쓴 글", in: document)
        let url = try temporaryFolder().appending(path: "새 문서.\(format)")
        // 새 문서의 ⌘S는 저장 창을 거쳐 이 갈래로 온다.
        #expect(save(document, to: url, .saveOperation) == nil)
        #expect(document.fileURL == url && !document.isDocumentEdited)
        try type("!", in: document)
        #expect(save(document, to: url, .saveOperation) == nil)
        let again = try EngineSession(opening: url)
        #expect(again.paragraphs.contains { $0.text.contains("처음 쓴 글!") })
        #expect(again.summary?.format == format)
        document.close()
    }

    @Test func 다른_이름으로_저장에서_형식을_바꾼다() throws {
        let (document, first) = try open()
        #expect(document.savingFormat == "hwpx")
        // 저장 창 자체는 창 없이 만들 수 없어 그 안에 놓일 칸만 본다.
        var picked: String?
        let picker = try #require(document.formatPicker { picked = $0 }.descendant(ChoiceField.self))
        #expect(picker.accessibilityValue() as? String == "한글 문서(hwpx)")
        picker.choose("hwp")
        #expect(picked == "hwp" && document.savingFormat == "hwp")
        #expect(document.fileNameExtension(forType: "한글 문서", saveOperation: .saveAsOperation) == "hwp")
        let url = first.deletingPathExtension().appendingPathExtension("hwp")
        #expect(save(document, to: url) == nil)
        #expect(document.session?.summary?.format == "hwp" && document.fileURL == url)
        #expect(try EngineSession(opening: url).paragraphs.map(\.text).contains("라마바"))
        document.close()
    }

    @Test func 잃는_것이_있으면_보여_주고_고른_대로_한다() throws {
        // 도형이 든 문서를 글만 내보내면 도형이 빠진다.
        let bench = try Bench.report()
        let url = try temporaryFolder().appending(path: "보고서.md")
        let original = HancomDocument.askLoss
        defer { HancomDocument.askLoss = original }
        var asked: [HancomDocument.LossQuestion] = []
        HancomDocument.askLoss = { asked.append($0); return .cancel }
        bench.window.export("md", to: url)
        #expect(asked.count == 1 && !asked[0].offersCopy && !FileManager.default.fileExists(atPath: url.path))
        #expect(asked[0].detail.contains("도형") && !asked[0].detail.contains("저장"), "내보내기는 저장이 아니다: \(asked[0].detail)")
        HancomDocument.askLoss = { _ in .accept }
        bench.window.export("md", to: url)
        let text = try String(contentsOf: url, encoding: .utf8)
        #expect(text.contains("# 1. 사업 개요") && text.contains("| 구분 |"))
        let plain = url.deletingPathExtension().appendingPathExtension("txt")
        bench.window.export("txt", to: plain)
        #expect(try String(contentsOf: plain, encoding: .utf8).contains("2026년 사업 추진 계획"))
        let pdf = url.deletingPathExtension().appendingPathExtension("pdf")
        bench.window.export("pdf", to: pdf)
        wait { bench.window.exporting == nil }
        #expect(try Data(contentsOf: pdf).starts(with: Data("%PDF".utf8)))
    }

    @Test func 연_파일에_저장하며_잃으면_원본을_지키는_길이_먼저다() throws {
        // 모델이 컨트롤의 자리로 쓰는 글자라 글로는 담지 못한다.
        let url = try temporaryFolder().appending(path: "보고서.v2.hwpx")
        try FileManager.default.copyItem(at: fixture("unsayable.hwpx"), to: url)
        let document = try HancomDocument(contentsOf: url, ofType: "한글 문서")
        document.makeWindowControllers()
        let before = try Data(contentsOf: url)
        try type("새 글", in: document)
        let (asking, opening) = (HancomDocument.askLoss, HancomDocument.openSavePanel)
        defer { (HancomDocument.askLoss, HancomDocument.openSavePanel) = (asking, opening) }
        var asked: [HancomDocument.LossQuestion] = []
        var opened = 0
        HancomDocument.openSavePanel = { _ in opened += 1 }
        HancomDocument.askLoss = { asked.append($0); return .saveCopy }
        #expect((save(document, to: url, .saveOperation) as? CocoaError)?.code == .userCancelled)
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
        #expect(opened == 1 && document.suggested?.name == "보고서.v2 사본" && document.suggested?.folder?.path == url.deletingLastPathComponent().path)
        let question = try #require(asked.first)
        #expect(question.offersCopy && question.confirm == "그래도 원본에 저장" && question.detail.hasPrefix("1쪽 "), "\(question)")
        #expect(try Data(contentsOf: url) == before && document.isDocumentEdited)
        let (alert, answers) = HancomDocument.lossAlert(question)
        #expect(alert.buttons.map(\.title) == ["다른 이름으로 저장…", "그래도 원본에 저장", "취소"] && answers == [.saveCopy, .accept, .cancel])
        #expect(alert.buttons[0].keyEquivalent == "\r" && alert.buttons[2].keyEquivalent == "\u{1b}")
        // 다른 이름으로 저장할 때는 원본을 잃을 일이 없다.
        HancomDocument.askLoss = { asked.append($0); return .accept }
        let copy = url.deletingLastPathComponent().appending(path: "보고서.v2 사본.hwpx")
        #expect(save(document, to: copy) == nil)
        #expect(asked.last?.offersCopy == false && asked.last?.confirm == "그래도 저장")
        #expect(try Data(contentsOf: url) == before && document.fileURL == copy)
        document.close()
    }

    /// AppKit은 시각이 달라진 파일을 덮을지 먼저 묻는다. 그 창이 뜨면 시험이 멈춘다.
    @Test func 밖에서_바뀐_파일은_덮지_않고_다른_이름을_권한다() throws {
        let (document, url) = try open()
        try type("새 글", in: document)
        let outside = try Data(contentsOf: fixture("equation.hwpx"))
        try outside.write(to: url)
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSinceNow: 60)], ofItemAtPath: url.path)
        let (asking, opening) = (HancomDocument.askElsewhere, HancomDocument.openSavePanel)
        defer { (HancomDocument.askElsewhere, HancomDocument.openSavePanel) = (asking, opening) }
        var said: [String] = []
        HancomDocument.askElsewhere = { said.append("\($0) \($1)"); return false }
        HancomDocument.openSavePanel = { _ in Issue.record("취소했는데 저장 창을 연다") }
        document.save(nil)
        wait { !said.isEmpty }
        #expect(said.count == 1 && said[0].contains("다른 응용 프로그램이 이 파일을 변경했습니다") && said[0].contains("그대로 있습니다"), "\(said)")
        #expect(try Data(contentsOf: url) == outside && document.isDocumentEdited)
        document.close()
        // 시각만 바뀌고 내용이 같으면 묻지 않고 저장한다.
        let (same, own) = try open()
        try type("새 글", in: same)
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSinceNow: 60)], ofItemAtPath: own.path)
        same.save(nil)
        wait { !same.isDocumentEdited }
        #expect(!same.isDocumentEdited && said.count == 1)
        same.close()
    }

    @Test func 저장_창에서_고른_자리가_막히면_적은_이름을_그대로_권한다() throws {
        let (document, url) = try open()
        try type("새 글", in: document)
        let closed = url.deletingLastPathComponent().appending(path: "잠긴 폴더")
        try FileManager.default.createDirectory(at: closed, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o555])
        defer { try? FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: closed.path) }
        let (asking, opening) = (HancomDocument.askElsewhere, HancomDocument.openSavePanel)
        defer { (HancomDocument.askElsewhere, HancomDocument.openSavePanel) = (asking, opening) }
        HancomDocument.askElsewhere = { _, _ in true }
        HancomDocument.openSavePanel = { _ in }
        #expect(save(document, to: closed.appending(path: "내가 적은 이름.v3.hwpx")) != nil)
        #expect(document.suggested?.name == "내가 적은 이름.v3" && document.suggested?.folder == .documentsDirectory)
        document.close()
    }

    @Test func 쓸_수_없는_파일은_열_때부터_말하고_다른_곳에_저장하면_거둔다() throws {
        let (first, url) = try open()
        #expect(try window(first).window?.subtitle == "")
        first.close()
        try FileManager.default.setAttributes([.posixPermissions: 0o444], ofItemAtPath: url.path)
        let document = try HancomDocument(contentsOf: url, ofType: "한글 문서")
        document.makeWindowControllers()
        let own = try window(document)
        own.refreshNow()
        #expect(own.window?.subtitle == "읽기 전용 파일" && own.state.engine.editable)
        try type("새 글", in: document)
        #expect(save(document, to: url.deletingLastPathComponent().appending(path: "다른 이름.hwpx")) == nil)
        // 자리가 바뀐 것은 다음 차례에 보고, 화면은 그 뒤에 고친다.
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
        own.refreshNow()
        #expect(own.window?.subtitle == "")
        document.close()
    }

    /// AppKit에 맡기면 처음 연 이름과 달라졌다며 저장할 때마다 묻는다.
    @Test(.timeLimit(.minutes(1))) func 다른_이름으로_저장한_뒤의_저장은_묻지_않고_그_파일에_한다() throws {
        let (document, url) = try open()
        let other = url.deletingLastPathComponent().appending(path: "다른 이름.hwpx")
        #expect(save(document, to: other, .saveAsOperation) == nil)
        for text in ["가", "나"] {
            try type(text, in: document)
            document.save(nil)
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.2))
            #expect(!document.isDocumentEdited && document.fileURL == other)
            #expect(try EngineSession(opening: other).paragraphs.contains { $0.text.contains(text) })
        }
        // Finder에서 이름을 바꾼 뒤에도 같다.
        let renamed = url.deletingLastPathComponent().appending(path: "바꾼 이름.hwpx")
        try FileManager.default.moveItem(at: other, to: renamed)
        document.fileURL = renamed
        try type("다", in: document)
        document.save(nil)
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.2))
        #expect(!document.isDocumentEdited && !FileManager.default.fileExists(atPath: other.path))
        document.close()
    }

    /// 휴지통에는 아무것도 쓰지 않고, 거기 있는지만 묻는다.
    @Test func 휴지통을_비웠어도_거기_있던_문서인_줄_안다() throws {
        let trash = try FileManager.default.url(for: .trashDirectory, in: .userDomainMask, appropriateFor: nil, create: false)
        #expect(HancomDocument.isTrashed(trash.appending(path: "\(UUID()).hwpx")))
        #expect(HancomDocument.isTrashed(trash.appending(path: "\(UUID())").appending(path: "없는 문서.hwpx")))
        #expect(!HancomDocument.isTrashed(.documentsDirectory.appending(path: "없는 문서.hwpx")))
    }

    @Test func 조합_중인_글자뿐이어도_끝낼_때_묻는_문서다() throws {
        let (document, _) = try open()
        let view = try #require(document.windowControllers.first as? DocumentWindowController).pageView
        #expect(!document.isDocumentEdited)
        view.setMarkedText("한", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(document.isDocumentEdited)
        view.finishComposing()
        #expect(document.isDocumentEdited && document.session?.isModified == true)
        document.close()
    }

    @Test func 도구의_칸에_치던_수도_저장되고_그것뿐이어도_닫을_때_묻는다() throws {
        let (document, url) = try open()
        let window = try #require(document.windowControllers.first as? DocumentWindowController)
        window.window?.setContentSize(CGSize(width: 1240, height: 800))
        window.refreshNow()
        try window.session.select(from: "s1/p2@0", to: "s1/p2@3")
        window.refreshNow()
        let field = try #require(window.workspace.ribbon.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "글자 크기" })
        window.window?.makeFirstResponder(field.input)
        #expect(!document.isDocumentEdited)
        field.input.currentEditor()?.string = "33"
        #expect(document.isDocumentEdited)
        document.save(nil)
        wait { !document.isDocumentEdited }
        let saved = try EngineSession(opening: url)
        try saved.select(from: "s1/p2@0", to: "s1/p2@3")
        #expect(try saved.properties(of: "char.format")[ "set.size"] == "33pt")
        document.close()
    }

    @Test func 가로로_만든_새_문서는_되돌려도_가로고_고치지_않은_문서다() throws {
        let setup = [EngineOperation("page.setup", ["at": "s1/p1", "set": ["landscape": true]])]
        let document = try HancomDocument(newDocument: "hwpx", setup: setup)
        let session = try #require(document.session)
        #expect(session.pageSize(0).width > session.pageSize(0).height && session.state?.canUndo == false && !session.isModified)
        session.undo()
        #expect(session.pageSize(0).width > session.pageSize(0).height)
        document.close()
    }

    @Test(arguments: [("보고서_v1.2.hwpx", "보고서_v1.2"), ("2026:12:25 회의.hwpx", "2026/12/25 회의"), ("계획.hwpx.hwpx", "계획.hwpx"), ("보고서_v1.2", "보고서_v1.2")]) func 내보낼_이름에서_확장자만_뗀다(file: String, name: String) throws {
        let url = try temporaryFolder().appending(path: file)
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
        // Finder에서 확장자를 숨긴 파일이면 창의 제목에 확장자가 없다.
        for hidden in [false, true] {
            try FileManager.default.setAttributes([.extensionHidden: hidden], ofItemAtPath: url.path)
            let document = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
            document.makeWindowControllers()
            #expect(try window(document).exportName == name, "\(document.displayName ?? "")")
            document.close()
        }
        let new = try HancomDocument(newDocument: "hwpx", setup: [])
        new.displayName = "제목 없음 1.5"
        new.makeWindowControllers()
        #expect(try window(new).exportName == "제목 없음 1.5")
        new.close()
    }

    @Test func 암호_문서는_내보낼_곳을_고르는_창에서_먼저_말한다() throws {
        let original = HancomDocument.askPassword
        defer { HancomDocument.askPassword = original }
        HancomDocument.askPassword = { _, _ in "abc123" }
        let locked = try HancomDocument(contentsOf: fixture("locked.hwpx"), ofType: "한글 문서")
        locked.makeWindowControllers()
        let warning = try #require(try window(locked).lockWarning)
        #expect(warning.contains("암호가 걸리지 않습니다"))
        let message = ImageExport(session: try #require(locked.session), name: "보고서", warning: warning).message
        #expect(message.hasPrefix(warning) && message.contains("폴더를 선택하세요"))
        // 아직 저장하지 않은 암호도 마찬가지다.
        let (document, _) = try open()
        #expect(try window(document).lockWarning == nil)
        try document.session?.setPassword(UUID().uuidString)
        #expect(try window(document).lockWarning != nil)
        for own in [locked, document] { own.close() }
    }

    /// 암호는 `abc123`이다. 틀리면 다시 묻고, 취소하면 열지 않는다.
    @Test func 암호_문서는_맞을_때까지_암호를_묻는다() throws {
        let original = HancomDocument.askPassword
        defer { HancomDocument.askPassword = original }
        var asked: [String] = []
        var answers: [String?] = ["wrong", "abc123"]
        HancomDocument.askPassword = { title, _ in
            asked.append(title)
            return answers.removeFirst()
        }
        let document = try HancomDocument(contentsOf: fixture("locked.hwpx"), ofType: "한글 문서")
        #expect(document.session != nil)
        #expect(asked == ["암호가 걸린 문서입니다", "암호가 올바르지 않습니다"])
        answers = [nil]
        #expect(throws: CocoaError.self) { try HancomDocument(contentsOf: fixture("locked.hwpx"), ofType: "한글 문서") }
    }
}

/// 저장이 막혔을 때 앱이 하는 일. 막히는 까닭마다의 말은 엔진의 시험이 본다.
@MainActor
@Suite(.serialized)
struct SaveFailureTests {
    @Test func 쓸_수_없는_폴더면_할_일을_말하고_고친_것과_복구본이_남는다() throws {
        let work = try temporaryFolder()
        let folder = work.appending(path: "잠긴 폴더")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        let url = folder.appending(path: "보고서.hwpx")
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
        let document = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
        let store = RecoveryStore(folder: work.appending(path: "Recovery"))
        document.recovery = RecoveryKeeper(for: document, slot: store.slot(), timing: .init(pause: 0, limit: 0))
        document.makeWindowControllers()
        try #require(document.windowControllers.first as? DocumentWindowController).pageView.insertText("새 ", replacementRange: NSRange(location: NSNotFound, length: 0))
        try FileManager.default.setAttributes([.posixPermissions: 0o555], ofItemAtPath: folder.path)
        defer { try? FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: folder.path) }
        // 복구본은 치기를 멈춘 뒤에 쓰인다. 기계가 바쁘면 늦으므로 놓일 때까지 기다린다.
        let limit = Date(timeIntervalSinceNow: 20)
        while (try? FileManager.default.contentsOfDirectory(atPath: store.folder.path).isEmpty) != false, Date() < limit { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }
        store.finish()
        #expect(document.isFileLocked && (document.windowControllers.first as? DocumentWindowController)?.window?.subtitle != "배포용 문서(읽기 전용)")
        let (asking, opening) = (HancomDocument.askElsewhere, HancomDocument.openSavePanel)
        defer { (HancomDocument.askElsewhere, HancomDocument.openSavePanel) = (asking, opening) }
        var (said, opened) = ("", 0)
        HancomDocument.askElsewhere = { said = "\($0) \($1)"; return true }
        HancomDocument.openSavePanel = { _ in opened += 1 }
        var failure: (any Error)?
        document.save(to: url, ofType: DocumentController.type, for: .saveOperation) { failure = $0 }
        #expect(said.contains("권한이 없") && said.contains("변경한 내용은 이 윈도우에 그대로") && said.contains("원본은 변경되지 않았습니다"), "\(said)")
        #expect((failure as? CocoaError)?.code == .userCancelled && opened == 0, "앞의 저장이 끝난 다음에 연다")
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
        #expect(opened == 1 && document.suggested?.name == "보고서 사본" && document.suggested?.folder == .documentsDirectory)
        #expect(document.isDocumentEdited)
        #expect(try Data(contentsOf: url) == Data(contentsOf: fixture("typing.hwpx")))
        #expect(try FileManager.default.contentsOfDirectory(atPath: store.folder.path).count == 1)

        // 다른 곳에 저장하면 이어진다.
        document.save(to: work.appending(path: "다른 이름.hwpx"), ofType: DocumentController.type, for: .saveAsOperation) { failure = $0 }
        store.finish()
        #expect(failure == nil && !document.isDocumentEdited)
        #expect(try FileManager.default.contentsOfDirectory(atPath: store.folder.path).isEmpty)
        document.close()
    }
}
