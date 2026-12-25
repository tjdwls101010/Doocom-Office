import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 머리말·꼬리말을 본문 위에서 고치기
@MainActor
struct RepeatedTests {
    private let bench: Bench
    private var view: PageView { bench.page }
    private var session: EngineSession { bench.session }

    init() throws {
        let session = try Report.make()
        try session.run([EngineOperation("page.break", ["at": "s1/p8"])])
        bench = Bench(session)
        bench.resize(CGSize(width: 1240, height: 900))
        try bench.pick(.caret("s1/p5@3"))
    }

    /// 쪽 위의 한 점을 `clicks`번 누른다. 사람이 누르듯 한 번 누른 사건부터 차례로 온다.
    private func click(_ point: CGPoint, page: Int = 0, clicks: Int = 1) throws {
        for count in 1...clicks {
            let place = view.viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                let event = try #require(NSEvent.mouseEvent(with: type, location: view.convert(place, to: nil), modifierFlags: [], timestamp: 0, windowNumber: bench.window.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: count, pressure: 1))
                type == .leftMouseDown ? view.mouseDown(with: event) : view.mouseUp(with: event)
            }
        }
        bench.window.refreshNow()
    }

    /// 머리말 "사업 추진 계획"(오른쪽 맞춤)의 글이 놓인 자리. 용지의 오른쪽 여백 바로 안이고 위 여백 바로 아래다.
    private func headerPoint() throws -> CGPoint {
        let paper = try #require(session.paper(ofPage: 0))
        return CGPoint(x: paper.width - paper.right - 12, y: paper.top + 5)
    }

    private var isInHeader: Bool { session.place?.to.contains("/h") == true }

    @Test("머리말은 두 번 눌러야 들어가고, 거기 커서가 보인다")
    func entering() throws {
        let point = try headerPoint()
        try click(point)
        #expect(!isInHeader)
        view.scroll(CGPoint(x: 0, y: view.pageFrames[1].minY - 10))
        try click(point, page: 1, clicks: 2)
        #expect(isInHeader && session.caret.page == 1 && session.caret.rect.height > 0, "\(session.caret)")
        #expect(view.visibleRect.intersects(view.viewRect(session.caret).insetBy(dx: -1, dy: 0)))
        // 그 안에서는 두 번 누르면 낱말이고, 고른 것이 그 쪽에 보인다.
        try click(point, page: 1, clicks: 2)
        #expect(session.paragraphSelection.length == 2, "계획")
        #expect(session.selectionAreas(on: 1).count == 1 && session.selectionAreas(on: 0).isEmpty)
    }

    @Test("Esc나 본문을 누르면 나온다")
    func leaving() throws {
        try bench.pick(.caret("s1/p5@3"))
        #expect(session.enterRepeated(onPage: 0, at: try headerPoint()))
        view.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        #expect(session.place?.to == "s1/p5@3")
        #expect(session.enterRepeated(onPage: 0, at: try headerPoint()))
        view.refresh()
        let body = try #require(session.areas(from: "s1/p2@0", to: "s1/p2@2").first).rect
        try click(CGPoint(x: body.midX, y: body.midY))
        #expect(session.place?.to.hasPrefix("s1/p2@") == true)
    }

    @Test("두 번 눌러 들어갔다가 Esc로 나오면 누르기 전의 자리다")
    func leavingToWhereItWas() throws {
        try bench.pick(.caret("s1/p1@6"))
        let start = try #require(session.place)
        try click(try headerPoint(), clicks: 2)
        #expect(isInHeader)
        view.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        #expect(session.place == start, "\(String(describing: session.place)) ≠ \(start)")
        view.insertText("새 ", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(session.paragraphs.first?.text.contains("새 ") == true && session.paragraphs.first?.text.hasSuffix("새 ") == false)
        // 머리말이 없는 곳을 두 번 누르면 여느 때처럼 거기의 낱말이다.
        let word = try #require(session.areas(from: "s1/p2@0", to: "s1/p2@2").first).rect
        try click(CGPoint(x: word.midX, y: word.midY), clicks: 2)
        #expect(session.place?.from == "s1/p2@0" && session.place?.to == "s1/p2@2")
    }

    @Test("보이지 않는 머리말에 들어가면 본문처럼 보이지 않고, 그렇다고 말한다")
    func hiddenHeader() throws {
        let count = session.paragraphs.filter { !$0.at.dropFirst(3).contains("/") }.count
        try session.run((1...count).map { EngineOperation("page.hide", ["at": .string("s1/p\($0)"), "header": true]) })
        view.refresh(contentChanged: true)
        #expect(try session.findNext(["text": "사업 추진 계획", "para": ["alignment": "right"]]))
        view.refresh()
        bench.window.refreshNow()
        #expect(isInHeader && view.isInRepeated)
        #expect(bench.window.workspace.status.message?.text.contains("보이지 않습니다") == true)
        view.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        #expect(!isInHeader && !view.isInRepeated && bench.window.workspace.status.message == nil)
    }

    @Test("머리말에서 꼬리말이 아닌 다른 머리말로 가면 잡을 것과 그림을 새로 한다")
    func anotherHeader() throws {
        try session.run([EngineOperation("section.split", ["at": "s1/p11"])])
        let first = try #require(session.paragraphs.first { $0.at.contains("/h") }).at
        try session.run([EngineOperation("page.header", ["at": "s2/p1", "text": "둘째 머리말"])])
        view.refresh(contentChanged: true)
        let second = try #require(session.paragraphs.first { $0.text == "둘째 머리말" }).at
        try session.select(from: first + "@0", to: first + "@0")
        view.refresh()
        let before = view.repeatedAt
        try session.select(from: second + "@0", to: second + "@0")
        view.refresh()
        #expect(before == first && view.repeatedAt == second)
        #expect(session.caret.page == session.pageCount - 1)
    }

    @Test("머리말의 틀린 낱말에도 밑줄이 그어진다")
    func spellingInHeader() throws {
        let header = try #require(session.paragraphs.first { $0.at.contains("/h") }).at
        try session.run([EngineOperation("text.insert", ["at": .string(header), "text": " 라마바"])])
        try session.select(from: header + "@0", to: header + "@0")
        view.refresh(contentChanged: true)
        view.spelling.checker = FakeChecker()
        view.spelling.check(in: view)
        let own = try #require(view.spelling.mistakes.first { $0.from.hasPrefix(header) })
        #expect(own.areas.count == 1)
    }

    @Test("머리말에서 친 글은 모든 쪽에 보이고, ⌘A와 지우기는 머리말만 비운다")
    func typing() throws {
        #expect(session.enterRepeated(onPage: 0, at: try headerPoint()))
        let body = session.paragraphs.filter { !$0.at.contains("/h") }.map(\.text)
        func ink(_ page: Int) throws -> Int { try dark(page, try #require(session.repeated(onPage: page)).rect) }
        let before = (try ink(0), try ink(1))
        view.doCommand(by: #selector(NSResponder.moveToBeginningOfDocument(_:)))
        view.insertText("고친 ", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(session.paragraphText == "고친 사업 추진 계획")
        #expect(try ink(0) > before.0 && ink(1) > before.1)
        view.selectAll(nil)
        view.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        #expect(session.paragraphText == "" && isInHeader)
        #expect(session.paragraphs.filter { !$0.at.contains("/h") }.map(\.text) == body)
    }

    /// 쪽의 한 네모 안에서 글자처럼 어두운 화소의 수
    private func dark(_ page: Int, _ rect: CGRect) throws -> Int {
        let size = session.pageSize(page)
        let image = try #require(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width), pixelsHigh: Int(size.height), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
        let context = try #require(NSGraphicsContext(bitmapImageRep: image)).cgContext
        context.setFillColor(.white)
        context.fill(CGRect(origin: .zero, size: size))
        context.translateBy(x: 0, y: size.height)
        context.scaleBy(x: 1, y: -1)
        session.draw(page: page, in: context)
        var count = 0
        for y in Int(rect.minY)..<Int(rect.maxY) { for x in Int(rect.minX)..<Int(rect.maxX) where (image.colorAt(x: x, y: y)?.redComponent ?? 1) < 0.6 { count += 1 } }
        return count
    }

    @Test("머리말을 고치는 동안 본문은 옅고 머리말은 그대로 진하다", arguments: [NSAppearance.Name.aqua, .darkAqua])
    func dimming(appearance: NSAppearance.Name) throws {
        bench.window.window?.appearance = NSAppearance(named: appearance)
        view.appearance = NSAppearance(named: appearance)
        view.scroll(.zero)
        let title = try #require(session.areas(from: "s1/p1@0", to: "s1/p1@5").first).rect
        let paper = try #require(session.paper(ofPage: 0))
        let top = CGRect(x: paper.width - paper.right - 80, y: paper.top, width: 80, height: 12)
        /// 화면에 그려진 네모 안의 가장 어두운 화소
        func darkest(_ rect: CGRect) throws -> CGFloat {
            let scroll = try #require(view.enclosingScrollView)
            let image = try Screen.shoot(scroll, "repeated-\(appearance.rawValue)-\(session.repeated(onPage: 0) == nil ? "본문" : "머리말")", scale: 1)
            let own = view.convert(view.viewRect(PagePlace(page: 0, rect: rect)), to: scroll)
            var least: CGFloat = 1
            for y in Int(own.minY)..<Int(own.maxY) { for x in Int(own.minX)..<Int(own.maxX) { least = min(least, image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB)?.redComponent ?? 1) } }
            return least
        }
        let plain = (try darkest(title), try darkest(top))
        #expect(plain.0 < 0.3 && plain.1 < 0.5)
        #expect(session.enterRepeated(onPage: 0, at: try headerPoint()))
        view.refresh()
        #expect(try darkest(title) > 0.45, "본문이 옅다")
        #expect(try darkest(top) < plain.1 + 0.1, "머리말은 그대로다")
        session.leaveRepeated()
        view.refresh()
        #expect(try darkest(title) < 0.3, "나오면 돌아온다")
    }

    @Test("배포용 문서에서는 머리말을 두 번 눌러도 들어가지 않는다")
    func distributed() throws {
        let own = Bench(try EngineSession(opening: fixture("distributed.hwp")))
        own.resize(CGSize(width: 1240, height: 900))
        let paper = try #require(own.session.paper(ofPage: 0))
        for x in stride(from: paper.left + 5, to: paper.width - paper.right, by: 20) { #expect(!own.session.enterRepeated(onPage: 0, at: CGPoint(x: x, y: paper.top + 5))) }
    }

    @Test("리본에서 머리말을 만들면 보던 쪽에 커서가 보인다")
    func created() throws {
        let own = Bench(try EngineSession(newDocument: "hwpx"))
        own.resize(CGSize(width: 1240, height: 900))
        own.window.run(EngineCall(.pageHeader, with: ["at": "s1/p1", "text": "새 머리말"]))
        #expect(own.session.place?.to.contains("/h") == true)
        #expect(own.session.caret.rect.height > 0)
        own.page.insertText("!", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(own.session.paragraphText.contains("!"))
    }
}
