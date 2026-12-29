import AppKit
import DesignSystem
import DoocomKit
import Testing
import UniformTypeIdentifiers

@testable import DoocomApp

/// 문서에 든 그림을 파일로 꺼내기: 메뉴, 저장 창, 모두 저장, 창 밖으로 끌기
@MainActor
final class PictureTests {
    private let bench: Bench
    private let folder = FileManager.default.temporaryDirectory.appending(path: "pictures-\(UUID().uuidString)")
    private var original: Data { Data(base64Encoded: Report.png)! }

    init() throws {
        bench = try Bench.report(.object(Report.picture))
        bench.resize(CGSize(width: 1240, height: 760))
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    deinit { try? FileManager.default.removeItem(at: folder) }

    private var state: DocumentState { bench.window.state }

    @Test("그림을 고르면 메뉴에 파일로 저장이 있고, 글이나 표를 고르면 없고 까닭을 말한다")
    func menu() throws {
        let command = CommandTable["object.picture"]
        #expect(state.picture == .found(1) && command.unavailable(in: state) == nil)
        #expect(ContextMenu.commands(state).contains(["object.picture"]))
        // 도형은 그림이 아니다.
        try bench.pick(.object(Report.box))
        #expect(state.picture == .none && !ContextMenu.commands(state).contains(["object.picture"]))
        #expect(command.unavailable(in: state) == "그림을 선택하면 사용할 수 있습니다")
        try bench.pick(.caret("s1/p3"))
        #expect(state.picture == .none)
        #expect(CommandTable["file.pictures"].unavailable(in: state) == nil)
        // 모든 쪽 보기에서는 고른 것이 보이지 않는다.
        try bench.pick(.object(Report.picture))
        bench.window.act(.allPages)
        #expect(command.unavailable(in: state) == Need.allPages && CommandTable["file.pictures"].unavailable(in: state) == nil)
        bench.window.act(.allPages)
        for word in ["그림 꺼내기", "그림 추출", "원본 그림", "사진 저장", "그림 저장", "그림 파일", "이미지 저장", "그림 내보내기", "이미지 추출"] {
            let found = CommandSearch.find(word, in: CommandTable.all).prefix(4).map(\.command.id.name)
            #expect(found.contains("object.picture") && found.contains("file.pictures"), "\(word) \(found)")
        }
    }

    @Test("배포용 문서에서는 두 항목이 꺼지고 까닭을 말한다")
    func locked() throws {
        let locked = Bench(try EngineSession(opening: fixture("distributed.hwp")))
        locked.window.refreshNow()
        for id in ["object.picture", "file.pictures"] as [CommandID] { #expect(CommandTable[id].unavailable(in: locked.window.state) == Need.noCopies) }
        #expect(throws: EngineError.self) { try locked.session.album(document: "가") }
    }

    @Test("저장 창은 원본의 형식과 문서에서 온 이름으로 뜨고, 저장한 것은 넣은 파일 그대로다")
    func one() throws {
        let export = PictureExport(album: try bench.session.album(of: Report.picture, document: "계획"))
        // 저장 창은 시스템의 다른 프로세스라 만드는 데 1분이 넘기도 한다. 창에 넣을 것만 본다.
        #expect(export.chosen == "png" && export.named("계획 v1.2-그림") == "계획 v1.2-그림.png" && export.named("다른 이름.png") == "다른 이름.png")
        #expect(!export.savesPNG, "원본이 열리는 그림이면 물을 것이 없다")
        let file = folder.appending(path: "가.png")
        try export.album.save(0, to: file)
        #expect(try Data(contentsOf: file) == original)
    }

    @Test("모두 저장은 번호를 붙이고, 있는 파일은 덮지 않으며, 이름의 /는 폴더가 되지 않는다")
    func every() throws {
        // 같은 그림을 한 번 더 넣어도 한 번만 꺼낸다.
        try bench.session.run([EngineOperation("picture.insert", ["at": "s1/p5", "data": .string(Report.png)])])
        let export = PictureExport(album: try bench.session.album(document: "2026/계획"), warning: "암호 없이 열립니다")
        #expect(export.message.hasPrefix("암호 없이 열립니다\n") && export.message.contains("그림 1개"))
        let tally = PictureExport.Tally()
        var steps: [Int] = []
        #expect(try export.work(to: folder, tally)({ done, _ in steps.append(done); return true }) == 1)
        #expect(steps == [1] && export.remark(tally) == "")
        let file = folder.appending(path: "2026:계획-그림 01.png")
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path) == [file.lastPathComponent] && Data(contentsOf: file) == original)
        #expect { try export.files(in: self.folder) } throws: { $0.localizedDescription.contains("이미 있습니다") }
    }

    @Test("그림이 없는 문서에서는 폴더를 묻지 않고 말한다")
    func nothing() throws {
        let empty = Bench(try EngineSession(opening: fixture("typing.hwpx")))
        empty.window.act(.saveAllPictures)
        #expect(empty.window.window?.attachedSheet == nil && empty.window.workspace.status.message?.text == "이 문서에는 그림이 없습니다")
    }

    @Test("고른 그림을 창 안에서 끌면 옮기는 끌기이고, 창 밖으로 나가면 파일이 된다")
    func draggingOut() throws {
        let begin = PageView.begin
        defer { PageView.begin = begin }
        var dragged: [NSDraggingItem] = []
        PageView.begin = { _, items, _ in dragged += items }
        let page = bench.page
        let place = try #require(bench.session.geometry(ofPage: 0)?.objects.first { $0.object == Report.picture })
        let window = try #require(page.window)
        let area = page.viewRect(PagePlace(page: 0, rect: place.rect))
        let start = page.convert(NSPoint(x: area.midX, y: area.midY), to: nil)
        func event(_ type: NSEvent.EventType, _ at: NSPoint) throws -> NSEvent { try #require(NSEvent.mouseEvent(with: type, location: at, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)) }
        page.mouseDown(with: try event(.leftMouseDown, start))
        page.mouseDragged(with: try event(.leftMouseDragged, NSPoint(x: start.x + 20, y: start.y)))
        #expect(page.handles.isDragging && page.handles.body?.object == Report.picture)
        #expect(try !page.dragPicture(with: event(.leftMouseDragged, NSPoint(x: -10, y: start.y))), "창의 가장자리를 조금 벗어난 것은 아직 옮기는 것이다")
        let recorded = bench.session.recorded
        page.mouseDragged(with: try event(.leftMouseDragged, NSPoint(x: -60, y: start.y)))
        #expect(!page.handles.isDragging && dragged.count == 1 && dragged.first?.item is NSFilePromiseProvider, "개체를 옮기던 것은 그만둔다")
        page.mouseUp(with: try event(.leftMouseUp, NSPoint(x: -60, y: start.y)))
        #expect(bench.session.recorded == recorded, "문서는 그대로다")
    }

    @Test("끌어낸 약속은 놓인 자리에 원본 파일을 만든다")
    func promise() throws {
        let album = try bench.session.album(of: Report.picture, document: "계획")
        let provider = try #require(PicturePromise.providers(album).first)
        let promise = try #require(provider.delegate as? PicturePromise)
        #expect(provider.fileType == UTType.png.identifier && promise.filePromiseProvider(provider, fileNameForType: provider.fileType) == "계획-그림.png")
        let file = folder.appending(path: "계획-그림 01.png")
        var failure: (any Error)?
        promise.filePromiseProvider(provider, writePromiseTo: file) { failure = $0 }
        #expect(failure == nil)
        #expect(try Data(contentsOf: file) == original)
    }
}
