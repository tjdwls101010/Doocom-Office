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
        #expect(save(document, to: moved, .saveOperation) != nil)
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
        let document = try HancomDocument(newDocument: format, setup: StartView.Template.landscape.setup)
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
        let original = HancomDocument.acceptLoss
        defer { HancomDocument.acceptLoss = original }
        var told: [String] = []
        HancomDocument.acceptLoss = { _, detail, _ in told.append(detail); return false }
        bench.window.export("md", to: url)
        #expect(told.count == 1 && !told[0].isEmpty && !FileManager.default.fileExists(atPath: url.path))
        HancomDocument.acceptLoss = { _, _, _ in true }
        bench.window.export("md", to: url)
        let text = try String(contentsOf: url, encoding: .utf8)
        #expect(text.contains("# 1. 사업 개요") && text.contains("| 구분 |"))
        let plain = url.deletingPathExtension().appendingPathExtension("txt")
        bench.window.export("txt", to: plain)
        #expect(try String(contentsOf: plain, encoding: .utf8).contains("2026년 사업 추진 계획"))
        let pdf = url.deletingPathExtension().appendingPathExtension("pdf")
        bench.window.export("pdf", to: pdf)
        #expect(try Data(contentsOf: pdf).starts(with: Data("%PDF".utf8)))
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
        #expect(asked == ["암호가 걸린 문서입니다", "암호가 맞지 않습니다"])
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
        var failure: (any Error)?
        document.save(to: url, ofType: DocumentController.type, for: .saveOperation) { failure = $0 }
        let said = try #require(failure).localizedDescription
        #expect(said.contains("권한이 없") && said.contains("다른 이름으로 저장") && said.contains("원본은 바뀌지 않았습니다"), "\(said)")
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
