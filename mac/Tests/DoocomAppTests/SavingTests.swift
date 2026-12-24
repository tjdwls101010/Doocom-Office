import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 메뉴와 단축키가 부르는 길로 저장한다. 엔진의 저장은 엔진의 시험이 본다.
@MainActor
@Suite(.serialized)
struct SavingTests {
    private func open() throws -> (HancomDocument, URL) {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appending(path: "저장.hwpx")
        let fixture = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../../tests/fixtures/typing.hwpx")
        try FileManager.default.copyItem(at: fixture, to: url)
        let document = try HancomDocument(contentsOf: url, ofType: "한글 문서")
        document.makeWindowControllers()
        return (document, url)
    }

    private func wait(until done: () -> Bool) {
        let limit = Date(timeIntervalSinceNow: 5)
        while !done(), Date() < limit { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }
    }

    @Test func 고친_문서는_저장_메뉴로_저장된다() throws {
        let (document, url) = try open()
        let before = try Data(contentsOf: url)
        let controller = try #require(document.windowControllers.first as? DocumentWindowController)
        let item = NSMenuItem(title: "저장", action: #selector(NSDocument.save(_:)), keyEquivalent: "s")
        controller.pageView.insertText("새 글", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(document.isDocumentEdited)
        #expect(document.validateUserInterfaceItem(item), "고친 문서에서 저장 메뉴가 꺼져 있다")
        document.save(nil)
        wait { !document.isDocumentEdited }
        #expect(!document.isDocumentEdited)
        #expect(try Data(contentsOf: url) != before, "파일이 그대로다")
        document.close()
    }
}
