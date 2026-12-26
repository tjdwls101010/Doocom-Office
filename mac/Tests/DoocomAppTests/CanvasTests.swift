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
    func pageView(_ view: PageView, opensLinkOnPage page: Int, at point: CGPoint) -> Bool { false }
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
    func ignore(_ word: String) {}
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

    @Test("두 번 누르면 낱말, 세 번 누르면 문단을 고른다")
    func clicks() throws {
        let place = try #require(session.areas(from: "s1/p2@0", to: "s1/p2@5").first).rect
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: place.midX, y: place.midY), clicks: 2))
        #expect(session.paragraphSelection.length > 1 && session.paragraphSelection.length < 10)
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: place.midX, y: place.midY), clicks: 3))
        #expect(session.paragraphSelection.length == session.paragraphText.utf16.count)
    }

    /// 둘째 문단의 글자 하나의 한가운데
    private func middle(_ paragraph: String, _ at: Int) throws -> CGPoint {
        let rect = try #require(session.areas(from: "\(paragraph)@\(at)", to: "\(paragraph)@\(at + 1)").first).rect
        return CGPoint(x: rect.midX, y: rect.midY)
    }

    @Test("두 번 누른 채 끌면 낱말씩, 세 번 누른 채 끌면 문단씩 고른다")
    func draggingByUnit() throws {
        // "두컴오피스는 …"의 첫 낱말은 여섯 글자다. 손이 조금 떨려도 낱말은 그대로다.
        try session.select(from: "s1/p2@0", to: "s1/p2@0")
        let text = session.paragraphText as NSString
        let words = text.components(separatedBy: " ")
        let (first, second) = (words[0].utf16.count, words[1].utf16.count)
        let (start, near) = (try middle("s1/p2", 2), try middle("s1/p2", 3))
        view.mouseDown(with: try mouse(.leftMouseDown, start, clicks: 2))
        view.mouseDragged(with: try mouse(.leftMouseDragged, near, clicks: 2))
        #expect(session.paragraphSelection == NSRange(location: 0, length: first))
        // 둘째 낱말의 가운데까지 끌면 두 낱말이다.
        view.mouseDragged(with: try mouse(.leftMouseDragged, try middle("s1/p2", first + 2), clicks: 2))
        #expect(session.paragraphSelection == NSRange(location: 0, length: first + 1 + second))
        view.mouseUp(with: try mouse(.leftMouseUp, near, clicks: 2))
        // 거꾸로 끌어도 처음 낱말은 남는다.
        view.mouseDown(with: try mouse(.leftMouseDown, try middle("s1/p2", first + 2), clicks: 2))
        view.mouseDragged(with: try mouse(.leftMouseDragged, start, clicks: 2))
        #expect(session.paragraphSelection == NSRange(location: 0, length: first + 1 + second))
        view.mouseUp(with: try mouse(.leftMouseUp, start, clicks: 2))
        // 문단
        view.mouseDown(with: try mouse(.leftMouseDown, start, clicks: 3))
        view.mouseDragged(with: try mouse(.leftMouseDragged, try middle("s1/p3", 1), clicks: 3))
        #expect(session.place?.from == "s1/p2@0" && session.place?.to == "s1/p3@3", "라마바의 끝까지")
        view.mouseUp(with: try mouse(.leftMouseUp, start, clicks: 3))
        // 놓은 뒤의 보통 끌기는 글자 단위다.
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: start.x - 20, y: start.y)))
        view.mouseDragged(with: try mouse(.leftMouseDragged, start))
        #expect(session.paragraphSelection.length < first)
    }

    @Test("문단의 왼쪽 여백을 두 번 누르면 그 문단의 첫 낱말이다")
    func doubleClickInMargin() throws {
        let rect = try #require(session.areas(from: "s1/p3@0", to: "s1/p3@1").first).rect
        view.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: rect.minX - 20, y: rect.midY), clicks: 2))
        #expect(session.place?.from == "s1/p3@0" && session.place?.to == "s1/p3@3", "\(String(describing: session.place))")
    }

    @Test("끌어 넘기는 중에 창이 초점을 잃으면 멈춘다")
    func losingFocusWhileHolding() async throws {
        window.setFrameOrigin(CGPoint(x: 200, y: 300))
        view.setZoom(3)
        view.scroll(.zero)
        func event(_ type: NSEvent.EventType, _ y: CGFloat) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(with: type, location: CGPoint(x: 350, y: y), modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        }
        view.mouseDown(with: try event(.leftMouseDown, 100))
        view.mouseDragged(with: try event(.leftMouseDragged, -30))
        NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: window)
        let held = view.visibleRect.minY
        try await Task.sleep(for: .milliseconds(400))
        #expect(view.visibleRect.minY == held)
    }

    @Test("조합 중에 글자 아닌 키가 오면 글자를 확정한 뒤에 한다", arguments: ["moveToEndOfParagraph:", "deleteToEndOfParagraph:", "moveWordRight:", "pageDown:", "moveBackward:"])
    func commandsEndComposing(key: String) throws {
        try session.select(from: "s1/p3@1", to: "s1/p3@1")
        view.setMarkedText("한", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        view.doCommand(by: Selector(key))
        #expect(!view.hasMarkedText() && view.markedRange().location == NSNotFound)
        #expect(session.paragraphs.contains { $0.at == "s1/p3" && $0.text.hasPrefix("라한") })
    }

    @Test("화면 밖까지 끌고 멈춰 있어도 계속 넘기며 고르고, 놓으면 멈춘다")
    func scrollsWhileHolding() async throws {
        // `autoscroll`은 화면의 가장자리도 본다. 창을 가장자리에서 떼어 둔다.
        window.setFrameOrigin(CGPoint(x: 200, y: 300))
        view.setZoom(3)
        view.scroll(.zero)
        func event(_ type: NSEvent.EventType, _ y: CGFloat) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(with: type, location: CGPoint(x: 350, y: y), modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        }
        view.mouseDown(with: try event(.leftMouseDown, 100))
        // 창의 아래쪽 끝보다 30포인트 밑
        view.mouseDragged(with: try event(.leftMouseDragged, -30))
        let first = view.visibleRect.minY
        // 다른 시험과 주 스레드를 나누어 써서 얼마나 걸릴지 모른다. 움직일 때까지 기다린다.
        for _ in 0..<500 where view.visibleRect.minY <= first + 20 { try await Task.sleep(for: .milliseconds(20)) }
        let held = view.visibleRect.minY
        #expect(held > first + 20, "\(first) → \(held)")
        view.mouseUp(with: try event(.leftMouseUp, -30))
        try await Task.sleep(for: .milliseconds(200))
        #expect(view.visibleRect.minY == held)
    }

    @Test("Home과 End는 줄의 끝으로, ⌃와 함께면 문서의 끝으로 가고, ⇧는 거기까지 고른다")
    func homeAndEnd() throws {
        func press(_ code: UInt16, _ modifiers: NSEvent.ModifierFlags = []) throws {
            let typed = code == 0x73 ? "\u{F729}" : "\u{F72B}"
            view.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers.union(.function), timestamp: 0, windowNumber: 0, context: nil, characters: typed, charactersIgnoringModifiers: typed, isARepeat: false, keyCode: code)))
        }
        try session.select(from: "s1/p3@1", to: "s1/p3@1")
        try press(0x77)
        #expect(session.place?.to == "s1/p3@3")
        try press(0x73)
        #expect(session.place?.to == "s1/p3@0")
        try press(0x77, .shift)
        #expect(session.place?.from == "s1/p3@0" && session.place?.to == "s1/p3@3")
        try press(0x73, .control)
        #expect(session.place?.to.hasPrefix("s1/p1@") == true && !session.hasSelection)
        try press(0x77, .control)
        #expect(session.place?.to.hasPrefix("s1/p\(session.paragraphs.count)@") == true)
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

    /// macOS의 검사기는 한국어 글에 섞인 영어 낱말을 모두 틀렸다고 한다. 실제 검사기로 본다.
    @Test("한국어에 섞인 바른 영어에는 밑줄을 긋지 않는다", arguments: [("이 문서의 numbers are mixed in to check spacing 부분", []), ("이 문서의 recieve 부분", ["recieve"])])
    func english(_ text: String, _ wrong: [String]) {
        #expect(SystemSpellChecker().mistakes(in: text).map { (text as NSString).substring(with: $0) } == wrong)
    }

    /// 앞의 숫자나 로마자 때문에 검사기가 틀렸다고 하는 말만 뺀다. 붙은 한글이나 앞의 영어가 틀렸으면 밑줄이 남는다. 한국어 검사기가 없는 Mac(GitHub의 실행기)에서는 볼 수 없다.
    @Test("숫자와 로마자에 바르게 붙은 조사와 단위에는 밑줄을 긋지 않는다", .enabled(if: NSSpellChecker.shared.checkSpelling(of: "건이며느", startingAt: 0, language: "ko", wrap: false, inSpellDocumentWithTag: 0, wordCount: nil).length > 0), arguments: [
        ("1,240건이며", false), ("2027년도에는", false), ("AI를", false), ("PDF로", false), ("1,240개소의", false), ("PDF으로는", false), ("2,300명이서", false), ("GDP의", false), ("3,000만원을", false), ("HWPX와", false), ("1,500여명", false), ("KTX보다", false), ("2027년도예는", false), ("갓다", false),
        ("2025~2027년도에는", false), ("12.5km를", false), ("5μg을", false), ("AI에게서도", false), ("AI입니다", false), ("AI야말로", false), ("3,500명", false), ("AI용", false), ("2027학년도에는", false), ("2027년도까지의", false), ("2025년부터는", false), ("1,000건부터", false),
        ("1,240건이며느", true), ("AI롤", true), ("1,240건이엿다", true), ("1,240갯소", true),
        ("AI은는", true), ("AI를를", true), ("AI에에", true), ("2027년도을", true), ("2027년도으로", true), ("1,240명를", true), ("Excle로", true),
    ])
    func attachedToNumbers(_ word: String, _ isWrong: Bool) {
        let text = "이것은 \(word) 말이다."
        #expect(SystemSpellChecker().mistakes(in: text).map { (text as NSString).substring(with: $0) } == (isWrong ? [word] : []))
    }

    @Test("공문서의 글머리로 쓴 'ㅇ'에는 밑줄을 긋지 않고, 치다 남은 낱자에는 긋는다", .enabled(if: NSSpellChecker.shared.checkSpelling(of: "건이며느", startingAt: 0, language: "ko", wrap: false, inSpellDocumentWithTag: 0, wordCount: nil).length > 0), arguments: [
        ("ㅇ 왼쪽 위 칸에 적는다", []), ("  ㅇ 왼쪽 위 칸에 적는다", []), ("왼쪽 위 ㅇ 칸에 적는다", ["ㅇ"]), ("ㅎ 왼쪽 위 칸에 적는다", ["ㅎ"]),
    ] as [(String, [String])])
    func bullet(_ text: String, _ wrong: [String]) {
        #expect(SystemSpellChecker().mistakes(in: text).map { (text as NSString).substring(with: $0) } == wrong)
    }

    @Test("클립보드에 든 것을 엔진이 고를 수 있게 모두 준다")
    func clipboard() throws {
        let board = FakeBoard()
        ClipboardBridge.write(try JSONDecoder().decode(ClipboardContent.self, from: Data(#"{"native": "QUJD", "html": "<b>가</b>", "text": "가"}"#.utf8)), to: board)
        #expect(ClipboardBridge.read(board, look: .keep) == ["native": "QUJD", "html": "<b>가</b>", "text": "가", "style": "keep"])
        #expect(ClipboardBridge.read(board, look: .text) == ["text": "가"])
        board.clear()
        board.put("<i>나</i>", .html)
        #expect(ClipboardBridge.read(board, look: .match) == ["html": "<i>나</i>", "style": "match"])
        board.clear()
        #expect(ClipboardBridge.read(board, look: .keep) == nil)
    }
}

/// 클립보드의 대역. 진짜 클립보드는 사용자가 쓰고 있어 시험이 건드리지 않는다.
@MainActor
final class FakeBoard: ClipboardBoard {
    private var items: [NSPasteboard.PasteboardType: String] = [:]
    func clear() { items = [:] }
    func put(_ text: String, _ type: NSPasteboard.PasteboardType) { items[type] = text }
    func text(_ type: NSPasteboard.PasteboardType) -> String? { items[type] }
    var png: Data? { nil }
}
