import AppKit
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 끌어온 것. 시스템이 주는 정보 가운데 쓰는 것만 채운다.
@MainActor
private final class Drag: NSObject, @preconcurrency NSDraggingInfo {
    let draggingPasteboard: NSPasteboard
    let draggingLocation: NSPoint
    let draggingSource: Any?
    let draggingSourceOperationMask: NSDragOperation

    init(_ board: NSPasteboard, at location: NSPoint, from source: Any? = nil, _ mask: NSDragOperation = .copy) {
        (draggingPasteboard, draggingLocation, draggingSource, draggingSourceOperationMask) = (board, location, source, mask)
    }

    var draggingDestinationWindow: NSWindow? { nil }
    var draggedImageLocation: NSPoint { draggingLocation }
    var draggedImage: NSImage? { nil }
    var draggingSequenceNumber: Int { 1 }
    var draggingFormation: NSDraggingFormation = .default
    var animatesToDestination = false
    var numberOfValidItemsForDrop = 1
    var springLoadingHighlight: NSSpringLoadingHighlight { .none }
    func slideDraggedImage(to screenPoint: NSPoint) {}
    func resetSpringLoading() {}
    func enumerateDraggingItems(options: NSDraggingItemEnumerationOptions, for view: NSView?, classes: [AnyClass], searchOptions: [NSPasteboard.ReadingOptionKey: Any], using block: (NSDraggingItem, Int, UnsafeMutablePointer<ObjCBool>) -> Void) {}
}

@MainActor
@Suite(.serialized)
struct DroppingTests {
    private let bench: Bench
    private var view: PageView { bench.page }
    private var session: EngineSession { bench.session }

    init() throws {
        bench = try Bench.report(.caret("s1/p1@0"))
        bench.resize(CGSize(width: 1240, height: 900))
    }

    private func board(_ write: (NSPasteboard) -> Void) -> NSPasteboard {
        let own = NSPasteboard(name: .init("doocom-test-\(UUID().uuidString)"))
        own.clearContents()
        write(own)
        return own
    }

    /// 글자 바로 앞의, 창에서의 자리
    private func place(_ at: String, _ offset: Int) throws -> NSPoint {
        let area = try #require(session.areas(from: "\(at)@\(offset)", to: "\(at)@\(offset + 1)").first)
        let rect = view.viewRect(area)
        return view.convert(CGPoint(x: rect.minX + 0.5, y: rect.midY), to: nil)
    }

    private func text(_ at: String) -> String { session.paragraphs.first { $0.at == at }?.text ?? "" }
    private func offset(of word: String, in at: String) throws -> Int { text(at).utf16.distance(from: text(at).startIndex, to: try #require(text(at).range(of: word)).lowerBound) }

    @Test("놓은 자리에 글과 그림이 들어가고 한 번에 되돌려진다. 끄는 동안 놓일 자리가 보이고 커서는 그대로다")
    func droppingIn() throws {
        let before = session.paragraphs
        let at = try offset(of: "Mac", in: "s1/p5")
        let caret = session.place
        let words = Drag(board { $0.setString("끌어온 글 ", forType: .string) }, at: try place("s1/p5", at))
        #expect(view.draggingEntered(words) == .copy && view.dropPlace?.at == "s1/p5@\(at)" && session.place == caret)
        view.draggingExited(words)
        #expect(view.dropPlace == nil)
        #expect(view.performDragOperation(words) && text("s1/p5").contains("끌어온 글 Mac"))
        #expect(session.undo() && session.paragraphs == before)
        // 그림 파일 둘
        let folder = try temporaryFolder()
        let files = try (1...2).map { index in
            let url = folder.appending(path: "그림\(index).png")
            let image = try #require(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 8, pixelsHigh: 8, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
            try #require(image.representation(using: .png, properties: [:])).write(to: url)
            return url
        }
        view.refresh(contentChanged: true)
        let count = { self.session.geometry(ofPage: 0)?.objects.filter { $0.kind == "picture" }.count ?? 0 }
        let pictures = count()
        #expect(view.performDragOperation(Drag(board { $0.writeObjects(files as [NSURL]) }, at: try place("s1/p5", 2))))
        #expect(count() == pictures + 2)
        #expect(session.undo() && session.paragraphs == before && count() == pictures)
    }

    @Test("끄는 동안에는 그림의 내용을 읽지 않고 갈래만 본다")
    func looksOnly() throws {
        #expect(PageView.looksDroppable(board { $0.writeObjects([URL(fileURLWithPath: "/없는 폴더/사진.heic")] as [NSURL]) }), "파일이 없어도 갈래로 안다")
        #expect(!PageView.looksDroppable(board { $0.writeObjects([URL(fileURLWithPath: "/없는 폴더/표.xlsx")] as [NSURL]) }))
        #expect(PageView.looksDroppable(board { $0.setData(Data([1]), forType: .tiff) }) && !PageView.looksDroppable(board { $0.setData(Data([1]), forType: .pdf) }))
    }

    @Test("고른 글을 끌면 옮겨지고, ⌥면 복사되며, 제자리에 놓으면 아무 일도 없다")
    func movingText() throws {
        let before = session.paragraphs
        let start = try offset(of: "Mac", in: "s1/p5")
        func drag(to spot: NSPoint, _ mask: NSDragOperation) throws -> Bool {
            try session.select(from: "s1/p5@\(start)", to: "s1/p5@\(start + 3)")
            let content = try #require(session.clipboard)
            view.draggedText = ("s1/p5@\(start)", "s1/p5@\(start + 3)")
            defer { view.draggedText = nil }
            return view.performDragOperation(Drag(board { ClipboardBridge.write(content, to: $0) }, at: spot, from: view, mask))
        }
        let recorded = session.recorded
        #expect(try !drag(to: place("s1/p5", start + 1), [.move, .copy]) && session.recorded == recorded && session.paragraphs == before)
        #expect(try drag(to: place("s1/p2", 0), [.move, .copy]))
        #expect(text("s1/p2").contains("Mac") && !text("s1/p5").contains("Mac"))
        #expect(session.state?.undoName == "글 옮기기" && session.undo() && session.paragraphs == before)
        view.refresh(contentChanged: true)
        #expect(try drag(to: place("s1/p2", 0), .copy))
        #expect(text("s1/p2").contains("Mac") && text("s1/p5").contains("Mac"))
        #expect(session.undo() && session.paragraphs == before)
    }

    @Test("고른 글을 누르고 끌지 않으면 커서가 거기에 서고, 조금 움직이면 끌기가 시작된다")
    func pressingSelection() throws {
        try session.select(from: "s1/p5@0", to: "s1/p5@8")
        let point = try place("s1/p5", 4)
        func event(_ type: NSEvent.EventType, _ by: CGFloat = 0) throws -> NSEvent { try #require(NSEvent.mouseEvent(with: type, location: NSPoint(x: point.x + by, y: point.y), modifierFlags: [], timestamp: 0, windowNumber: view.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)) }
        view.mouseDown(with: try event(.leftMouseDown))
        #expect(session.place?.to == "s1/p5@8", "누르기만 해서는 풀리지 않는다")
        view.mouseDragged(with: try event(.leftMouseDragged, 2))
        #expect(view.draggedText == nil)
        view.mouseUp(with: try event(.leftMouseUp, 2))
        #expect(session.place?.from == "s1/p5@4" && session.place?.to == "s1/p5@4")
    }

    @Test("한글 문서를 놓으면 열고, 다른 파일과 배포용 문서에는 놓을 수 없다")
    func documents() throws {
        let open = DocumentDrop.open
        defer { DocumentDrop.open = open }
        var opened: [String] = []
        DocumentDrop.open = { opened.append($0.lastPathComponent) }
        func files(_ names: [String]) -> NSPasteboard { board { $0.writeObjects(names.map { URL(fileURLWithPath: "/tmp/\($0)") } as [NSURL]) } }
        let recorded = session.recorded
        let start = HomeView(recents: { [] })
        for own in [view, bench.window.workspace, start] as [NSView] {
            let drag = Drag(files(["가.hwp", "나.HWPX"]), at: try place("s1/p5", 2))
            #expect(own.draggingEntered(drag) == .copy && own.performDragOperation(drag))
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            #expect(opened == ["가.hwp", "나.HWPX"])
            opened = []
            let mixed = Drag(files(["가.hwp", "표.xlsx"]), at: try place("s1/p5", 2))
            #expect(own.draggingEntered(mixed) == [])
        }
        #expect(session.recorded == recorded && view.dropPlace == nil)
        let locked = Bench(try EngineSession(opening: fixture("distributed.hwp")))
        #expect(locked.page.draggingEntered(Drag(board { $0.setString("글", forType: .string) }, at: .zero)) == [])
    }
}
