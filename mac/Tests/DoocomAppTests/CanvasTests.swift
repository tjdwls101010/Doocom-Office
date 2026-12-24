import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 본문 화면이 부탁한 것을 적어 두는 대역
@MainActor
final class CanvasSpy: PageViewDelegate {
    var ran: [EngineCall] = []
    var refusals: [String] = []
    func pageViewDidChange(contentChanged: Bool) {}
    func pageView(_ view: PageView, refused reason: String) { refusals.append(reason) }
    func pageView(_ view: PageView, handles event: NSEvent) -> Bool { false }
    func pageView(_ view: PageView, run call: EngineCall) { ran.append(call) }
    func pageView(_ view: PageView, menuFor event: NSEvent) -> NSMenu? { nil }
    func pageViewDidScrollOrZoom() {}
    func pageView(_ view: PageView, allows command: CommandID) -> Bool { true }
}

/// 틀린 낱말을 정해 둔 검사기
struct FakeChecker: SpellChecking {
    func mistakes(in text: String) -> [NSRange] {
        let range = (text as NSString).range(of: "라마바")
        return range.location == NSNotFound ? [] : [range]
    }
    func guesses(for word: String) -> [String] { ["나마바"] }
    func learn(_ word: String) {}
}

/// 본문 위의 마우스·트랙패드·VoiceOver
@MainActor
struct CanvasTests {
    let view: PageView
    let session: EngineSession
    let spy = CanvasSpy()
    private let scroll = NSScrollView(frame: CGRect(x: 0, y: 0, width: 700, height: 500))
    private let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 700, height: 500), styleMask: [.titled], backing: .buffered, defer: true)

    init() throws {
        session = try EngineSession(opening: fixture("typing.hwpx"))
        view = PageView(session: session)
        scroll.documentView = view
        window.contentView = scroll
        view.delegate = spy
        view.setFrameSize(view.frame.size)
    }

    /// 쪽 위의 점을 누르거나 끄는 이벤트
    private func mouse(_ type: NSEvent.EventType, _ point: CGPoint, clicks: Int = 1, _ modifiers: NSEvent.ModifierFlags = []) throws -> NSEvent {
        let place = view.viewRect(PagePlace(page: 0, rect: CGRect(origin: point, size: .zero))).origin
        return try #require(NSEvent.mouseEvent(
            with: type, location: view.convert(place, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1
        ))
    }

    @Test("확대해도 손가락 아래의 글이 제자리에 있다")
    func zoomKeepsAnchor() {
        view.setZoom(1)
        view.scroll(CGPoint(x: 0, y: 200))
        let anchor = CGPoint(x: view.visibleRect.minX + 300, y: view.visibleRect.minY + 250)
        let before = view.pagePoint(anchor)
        view.setZoom(2, around: anchor)
        let after = view.pagePoint(CGPoint(x: view.visibleRect.minX + 300, y: view.visibleRect.minY + 250))
        #expect(view.zoom == 2 && after.page == before.page)
        #expect(abs(after.point.x - before.point.x) < 1 && abs(after.point.y - before.point.y) < 1)
        view.setZoom(100)
        #expect(view.zoom == 5, "끝없이 커지지 않는다")
    }

    @Test("칸 경계를 끌면 끈 만큼을 밀리미터로 말한다")
    func columnBorder() throws {
        view.setZoom(1)
        view.handles.source = { _ in PageGeometry(tables: [.init(at: "s1/p4/t1", columns: [100, 200, 300], rows: [100, 130, 160])]) }
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: 201, y: 115)))
        #expect(view.handles.isDragging)
        view.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: 229.35, y: 118)))
        view.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: 229.35, y: 118)))
        // 28.35pt = 10mm
        let call = try #require(spy.ran.first)
        #expect(call.command == .tableMoveBorder)
        #expect(call.arguments(DocumentState()) == ["at": "s1/p4/t1", "what": "column", "index": 1, "by_mm": 10])
        // 표의 왼쪽 끝은 칸의 경계가 아니다.
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: 100, y: 115)))
        #expect(!view.handles.isDragging)
    }

    @Test("그림의 모서리를 끌면 비율을 지키고, 고르지 않은 그림은 끌리지 않는다")
    func pictureHandles() throws {
        view.setZoom(1)
        view.handles.source = { _ in PageGeometry(objects: [.init(at: "s1/p2/o1", kind: "picture", x: 100, y: 200, width: 200, height: 100)]) }
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: 300, y: 300)))
        #expect(!view.handles.isDragging)
        view.handles.selected = "s1/p2/o1"
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: 300, y: 300)))
        view.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: 400, y: 310)))
        view.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: 400, y: 310)))
        // 너비가 200에서 300으로 1.5배이므로 높이는 150pt = 52.92mm다.
        #expect(spy.ran.first?.arguments(DocumentState()) == ["at": "s1/p2/o1", "width_mm": 105.83, "height_mm": 52.92])
        #expect(CanvasHandles.resized(CGRect(x: 0, y: 0, width: 200, height: 100), 1, 1, by: CGSize(width: 100, height: 10), isProportional: false).size == CGSize(width: 300, height: 110))
        #expect(CanvasHandles.resized(CGRect(x: 100, y: 0, width: 200, height: 100), -1, 0, by: CGSize(width: 50, height: 0), isProportional: true) == CGRect(x: 150, y: 0, width: 150, height: 100), "왼쪽을 끌면 오른쪽이 제자리다")
    }

    @Test("두 번 누르면 낱말, 세 번 누르면 문단을 고른다")
    func clicks() throws {
        let place = try #require(session.areas(from: "s1/p2@0", to: "s1/p2@5").first).rect
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: place.midX, y: place.midY), clicks: 2))
        #expect(session.paragraphSelection.length > 1 && session.paragraphSelection.length < 10)
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: place.midX, y: place.midY), clicks: 3))
        #expect(session.paragraphSelection.length == session.paragraphText.utf16.count)
    }

    @Test("⌥와 화살표로 낱말을 건너뛰고, F3 뒤에는 옮기는 만큼 고른다")
    func words() throws {
        // "사이에 😀 이모지"
        try session.select(from: "s1/p5@0", to: "s1/p5@0")
        view.doCommand(by: #selector(NSResponder.moveWordRight(_:)))
        #expect(session.paragraphSelection == NSRange(location: 4, length: 0) || session.paragraphSelection == NSRange(location: 3, length: 0))
        view.isExtending = true
        view.doCommand(by: #selector(NSResponder.moveRight(_:)))
        #expect(session.paragraphSelection.length > 0)
        view.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        #expect(!view.isExtending)
        try session.select(from: "s1/p3@3", to: "s1/p3@3")
        view.doCommand(by: #selector(NSResponder.deleteWordBackward(_:)))
        #expect(session.paragraphText == "")
    }

    @Test("VoiceOver가 본문을 읽고 고를 수 있다")
    func accessibility() throws {
        let text = try #require(view.accessibilityValue() as? String)
        // 첫 문단의 맨 앞에는 용지 설정이 한 자리를 차지한다. 소리로는 빈칸이다.
        #expect(text.hasPrefix(" 글자 입력 시험\n두컴오피스는"))
        #expect(view.accessibilityRole() == .textArea && view.isAccessibilityElement())
        let range = (text as NSString).range(of: "라마바")
        view.setAccessibilitySelectedTextRange(range)
        #expect(session.paragraphText == "라마바")
        #expect(view.accessibilitySelectedTextRange() == range)
        #expect(view.accessibilitySelectedText() == "라마바")
        // 셋째 문단은 앞에 줄바꿈이 둘이다.
        #expect(view.accessibilityLine(for: range.location) == 2)
        #expect(view.accessibilityRange(forLine: 2) == NSRange(location: range.location, length: 4))
        #expect(view.accessibilityFrame(for: range).width > 10)
        view.insertText("새 ", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect((view.accessibilityValue() as? String)?.contains("라마바") == false, "고친 뒤에는 새 글을 읽는다")
    }

    @Test("맞춤법이 틀린 낱말에 밑줄을 긋고, 치는 동안에는 거둔다")
    func spelling() throws {
        view.spelling.checker = FakeChecker()
        view.spelling.check(in: view)
        let mistake = try #require(view.spelling.mistakes.first)
        #expect(mistake.word == "라마바" && mistake.from == "s1/p3@0" && mistake.to == "s1/p3@3")
        #expect(mistake.areas == session.areas(from: "s1/p3@0", to: "s1/p3@3"))
        view.insertText("가", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(view.spelling.mistakes.isEmpty)
        view.setMarkedText("ㅎ", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        view.spelling.check(in: view)
        #expect(view.spelling.mistakes.isEmpty, "조합하는 동안에는 검사하지 않는다")
    }

    @Test("클립보드의 것은 모양을 가장 많이 지키는 꼴로 붙인다")
    func clipboard() throws {
        let board = FakeBoard()
        ClipboardBridge.write(try JSONDecoder().decode(ClipboardContent.self, from: Data(#"{"native": "QUJD", "html": "<b>가</b>", "text": "가"}"#.utf8)), to: board)
        #expect(ClipboardBridge.read(board, look: .source) == ["native": "QUJD", "look": "source"])
        #expect(ClipboardBridge.read(board, look: .text) == ["text": "가", "look": "text"])
        board.clear()
        board.put("<i>나</i>", .html)
        #expect(ClipboardBridge.read(board, look: .match) == ["html": "<i>나</i>", "look": "match"])
        board.clear()
        #expect(ClipboardBridge.read(board, look: .source) == nil)
    }
}

/// 클립보드의 대역. 진짜 클립보드는 사용자가 쓰고 있어 시험이 건드리지 않는다.
@MainActor
private final class FakeBoard: ClipboardBoard {
    private var items: [NSPasteboard.PasteboardType: String] = [:]
    func clear() { items = [:] }
    func put(_ text: String, _ type: NSPasteboard.PasteboardType) { items[type] = text }
    func text(_ type: NSPasteboard.PasteboardType) -> String? { items[type] }
    var png: Data? { nil }
}
