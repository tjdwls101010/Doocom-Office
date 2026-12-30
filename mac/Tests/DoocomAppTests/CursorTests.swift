import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 커서는 누르면 무슨 일이 날지 말한다. 그래서 자리마다 커서와, 그 자리를 실제로 누른 결과를 함께 본다.
@MainActor
@Suite(.serialized)
struct CursorTests {
    private let bench: Bench
    private var view: PageView { bench.page }
    private var session: EngineSession { bench.session }

    init() throws { bench = Bench(try Report.make()) }

    private func event(_ type: NSEvent.EventType, _ point: CGPoint, page: Int, in view: PageView, _ modifiers: NSEvent.ModifierFlags = [], clicks: Int = 1) throws -> NSEvent {
        let at = view.viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
        return try #require(NSEvent.mouseEvent(with: type, location: view.convert(at, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1))
    }

    /// 포인터를 올렸을 때의 커서
    private func cursor(_ point: CGPoint, page: Int = 0, _ modifiers: NSEvent.ModifierFlags = [], in own: Bench? = nil) throws -> NSCursor {
        let view = (own ?? bench).page
        NSCursor.crosshair.set()
        view.mouseMoved(with: try event(.mouseMoved, point, page: page, in: view, modifiers))
        return NSCursor.current
    }

    private func click(_ point: CGPoint, page: Int = 0, times: Int = 1, in own: Bench? = nil) throws {
        let view = (own ?? bench).page
        for count in 1...times {
            view.mouseDown(with: try event(.leftMouseDown, point, page: page, in: view, clicks: count))
            view.mouseUp(with: try event(.leftMouseUp, point, page: page, in: view, clicks: count))
        }
    }

    private enum Result { case picks, caret }

    /// 커서가 말한 것과 누른 결과가 같다.
    private func check(_ name: String, _ point: CGPoint, page: Int = 0, _ expected: Result, in own: Bench? = nil) throws {
        let bench = own ?? bench
        try bench.pick(.caret("s1/p1@0"))
        let (recorded, start) = (bench.session.recorded, bench.session.place?.caret)
        #expect(try cursor(point, page: page, in: bench) == (expected == .picks ? .arrow : .iBeam), "\(name)의 커서")
        // 앞의 선택을 늘리려는 ⇧는 어디서나 글의 커서다.
        #expect(try cursor(point, page: page, .shift, in: bench) == .iBeam, "\(name)에 ⇧")
        #expect(bench.session.context?.isObjectPicked == false && bench.session.place?.caret == start, "\(name): 포인터를 올리기만 했다")
        try click(point, page: page, in: bench)
        #expect(bench.session.context?.isObjectPicked == (expected == .picks), "\(name)을 누른 결과")
        #expect(bench.session.recorded == recorded, "\(name)")
        // 고른 뒤에는 옮기거나 크기를 바꾸는 커서고, 글자처럼 놓인 것이면 화살표다.
        if expected == .picks { #expect(try cursor(point, page: page, in: bench) != .iBeam, "\(name)을 고른 뒤") }
    }

    private func object(_ bench: Bench, _ is_: (PageGeometry.Object) -> Bool) throws -> (page: Int, rect: CGRect) {
        let all = (0..<bench.session.pageCount).compactMap { page in bench.session.geometry(ofPage: page)?.objects.first(where: is_).map { (page, $0.rect) } }
        return try #require(all.first)
    }
    private func middle(_ rect: CGRect) -> CGPoint { CGPoint(x: rect.midX, y: rect.midY) }

    @Test("그림, 도형, 수식, 차트 위에서는 화살표이고 누르면 골라진다. 글상자는 테두리만 그렇고 안은 글이다")
    func objects() throws {
        let (picture, shape) = (try object(bench) { $0.object == Report.picture }, try object(bench) { $0.object == Report.box })
        try check("그림", middle(picture.rect), page: picture.page, .picks)
        try check("도형", middle(shape.rect), page: shape.page, .picks)
        let equation = Bench(try EngineSession(opening: fixture("equation.hwpx")))
        let own = try object(equation) { $0.kind == "equation" }
        try check("수식", middle(own.rect), page: own.page, .picks, in: equation)
        let report = Bench(try EngineSession(newDocument: "hwpx", template: "work-report"))
        let chart = try object(report) { $0.kind == "embedded" }
        try check("차트", middle(chart.rect), page: chart.page, .picks, in: report)

        try session.run([EngineOperation("shape.insert", ["at": "s1/p13", "kind": "text_box", "width": "40mm", "height": "15mm", "text": "글상자의 글"])])
        view.refresh(contentChanged: true)
        let box = try object(bench) { $0.kind == "text_box" }
        try check("글상자의 안", middle(box.rect), page: box.page, .caret)
        for (name, point) in [("왼쪽", CGPoint(x: box.rect.minX + 1, y: box.rect.midY)), ("오른쪽", CGPoint(x: box.rect.maxX - 1, y: box.rect.midY)), ("위", CGPoint(x: box.rect.midX, y: box.rect.minY + 1)), ("아래", CGPoint(x: box.rect.midX, y: box.rect.maxY - 1))] {
            try check("글상자의 \(name) 테두리", point, page: box.page, .picks)
        }
    }

    @Test("글 뒤에 깔린 그림은 글이 덮은 자리에서 글이고, 표 안의 그림과 겹친 그림은 엔진이 고르는 것과 같다")
    func layered() throws {
        try session.run([EngineOperation("picture.insert", ["at": .string("\(Report.table)/r2c4/p1"), "data": .string(Report.png), "width": "15mm", "height": "8mm"])])
        view.refresh(contentChanged: true)
        let inside = try object(bench) { $0.object.hasPrefix(Report.table + "/r2c4") && $0.kind != "table" }
        try check("칸의 그림", middle(inside.rect), page: inside.page, .picks)

        try session.run([EngineOperation("shape.insert", ["at": "s1/p13", "kind": "rectangle", "width": "120mm", "height": "200pt", "as_character": false])])
        try session.run([EngineOperation("object.format", ["object": "s1/p13/o1", "set": ["wrap": "behind_text", "vertical": ["from": "page", "align": "start", "offset": "0pt"], "horizontal": ["from": "page", "align": "start", "offset": "0pt"]]])])
        view.refresh(contentChanged: true)
        let now = try object(bench) { $0.object == "s1/p13/o1" }
        let body = try #require(session.paper(ofPage: now.page)).body.rect
        let word = try #require(session.areas(from: "\(Report.body)@6", to: "\(Report.body)@8").first)
        try #require(now.page == word.page && now.rect.contains(middle(word.rect)), "\(now) \(word)")
        try check("글 뒤의 도형 위의 글", middle(word.rect), page: word.page, .caret)
        // 글과 도형이 겹친 쪽을 촘촘히 훑어, 어디서나 커서와 누른 결과가 맞다.
        var seen: Set<Bool> = []
        for x in stride(from: body.minX + 2, to: body.maxX, by: 31) {
            for y in stride(from: body.minY + 2, to: body.maxY, by: 23) {
                let point = CGPoint(x: x, y: y)
                try bench.pick(.caret("s1/p1@0"))
                let own = try cursor(point)
                // 표의 경계는 크기를 바꾸는 커서다. 한 번 누르면 글이나 개체다.
                guard own == .arrow || own == .iBeam, !Press.at(viewPoint(point), in: view).press.isLine else { continue }
                try click(point)
                #expect(session.context?.isObjectPicked == (own == .arrow), "\(point)")
                seen.insert(own == .arrow)
            }
        }
        #expect(seen == [true, false], "두 가지를 다 지났다")
    }

    private func viewPoint(_ point: CGPoint) -> CGPoint { view.viewRect(PagePlace(page: 0, rect: CGRect(origin: point, size: .zero))).origin }

    @Test("표의 왼쪽과 위쪽 테두리는 화살표이고 두 번 누르면 속성이다. 나머지 선은 크기를 바꾸는 커서 그대로다")
    func borders() throws {
        let own = try #require(session.geometry(ofPage: 0)?.tables.first { $0.table == Report.table })
        let (row, column) = ((own.rows[1].at + own.rows[2].at) / 2, (own.columns[1].at + own.columns[2].at) / 2 + 15)
        let places: [(String, CGPoint, NSCursor)] = [
            ("왼쪽", CGPoint(x: own.rect.minX, y: row), .arrow), ("위", CGPoint(x: column, y: own.rect.minY), .arrow), ("오른쪽", CGPoint(x: own.rect.maxX, y: row), .resizeLeftRight), ("아래", CGPoint(x: column, y: own.rect.maxY), .resizeUpDown),
            ("안쪽 세로", CGPoint(x: own.columns[1].at, y: row), .resizeLeftRight), ("안쪽 가로", CGPoint(x: column, y: own.rows[1].at), .resizeUpDown),
        ]
        for (name, point, expected) in places {
            try bench.pick(.caret("s1/p1@0"))
            #expect(try cursor(point) == expected, "\(name)")
            try click(point)
            #expect(session.context?.isObjectPicked == false && bench.window.dialog == nil, "\(name)을 한 번")
            try click(point, times: 2)
            #expect(bench.window.dialog?.title == "표·셀 속성", "\(name)을 두 번")
            bench.window.dialog?.close()
        }
        try check("칸 안", CGPoint(x: (own.columns[2].at + own.columns[3].at) / 2, y: row), .caret)
    }

    @Test("링크가 걸린 그림은 화살표이고 ⌘을 누르면 손가락이 되며 주소를 보인다. 떼면 화살표로 돌아온다")
    func links() throws {
        try session.run([EngineOperation("field.hyperlink", ["from": "s1/p10@0", "to": "s1/p10@1", "kind": "web", "target": "https://example.com"])])
        view.refresh(contentChanged: true)
        let picture = try object(bench) { $0.kind == "picture" }
        let point = middle(picture.rect)
        try check("링크가 걸린 그림", point, page: picture.page, .picks)
        try bench.pick(.caret("s1/p1@0"))
        #expect(try cursor(point, page: picture.page) == .arrow && view.hovered?.link.link != nil, "누르기 전에 주소를 안다")
        #expect(try cursor(point, page: picture.page, .command) == .pointingHand)
        #expect(try cursor(point, page: picture.page) == .arrow)
        // 골라 둔 뒤에도 ⌘누르기는 링크를 연다.
        try click(point, page: picture.page)
        #expect(session.context?.isObjectPicked == true)
        #expect(try cursor(point, page: picture.page, .command) == .pointingHand && view.hovered?.link.link != nil)
    }

    @Test("줄여 봐도 첫 줄과 첫 칸의 빈칸 안은 글이고, 두 번 눌러 속성이 열리는 테두리만 화살표다")
    func smallEdges() throws {
        let own = try #require(session.geometry(ofPage: 0)?.tables.first { $0.table == Report.table })
        // 첫 줄의 오른쪽 끝 가까이. 글이 없는 자리다.
        let (x, top, height) = (own.columns[2].at - 12, own.rect.minY, own.rows[1].at - own.rows[0].at)
        for zoom in [0.5, 0.75, 1] as [CGFloat] {
            view.setZoom(zoom)
            for step in stride(from: 0.02, to: 1, by: 0.04) {
                let isArrow = try cursor(CGPoint(x: x, y: top + height * step)) == .arrow
                // 칸의 4분의 1까지만 테두리다.
                if step > 0.26 { #expect(!isArrow, "\(zoom)배에서 칸의 안쪽 \(step)") }
                if step < 0.03 { #expect(isArrow, "\(zoom)배의 테두리") }
            }
        }
        view.setZoom(1)
    }

    @Test("고른 그림의 손잡이 여덟에서는 그 방향으로 크기를 바꾸는 커서다. 꼭지점은 대각선이다")
    func handles() throws {
        guard #available(macOS 15, *) else { return }
        try bench.pick(.object(Report.box))
        let own = try object(bench) { $0.object == Report.box }
        let rect = own.rect
        let all: [(CGPoint, NSCursor.FrameResizePosition)] = [
            (CGPoint(x: rect.minX, y: rect.minY), .topLeft), (CGPoint(x: rect.midX, y: rect.minY), .top), (CGPoint(x: rect.maxX, y: rect.minY), .topRight), (CGPoint(x: rect.maxX, y: rect.midY), .right),
            (CGPoint(x: rect.maxX, y: rect.maxY), .bottomRight), (CGPoint(x: rect.midX, y: rect.maxY), .bottom), (CGPoint(x: rect.minX, y: rect.maxY), .bottomLeft), (CGPoint(x: rect.minX, y: rect.midY), .left),
        ]
        for (point, position) in all { #expect(try cursor(point, page: own.page) == .frameResize(position: position, directions: .all), "\(position)") }
    }

    @Test("macOS 14에는 대각선 커서가 없다. 좌우의 것을 기울여, 꼭지점마다 맞는 쪽을 가리킨다")
    func slanted() throws {
        /// 커서의 그림에서 이 구석의 4분의 1에 칠해진 양
        func ink(_ cursor: NSCursor, _ right: Bool, _ top: Bool) -> CGFloat {
            let (side, size) = (40, cursor.image.size)
            let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
            cursor.image.draw(in: CGRect(x: (40 - size.width) / 2, y: (40 - size.height) / 2, width: size.width, height: size.height))
            NSGraphicsContext.restoreGraphicsState()
            var sum: CGFloat = 0
            for x in 0..<side / 2 { for y in 0..<side / 2 { sum += image.colorAt(x: right ? side - 1 - x : x, y: top ? y : side - 1 - y)?.alphaComponent ?? 0 } }
            return sum
        }
        let (down, up) = (Press.slanted(falls: true), Press.slanted(falls: false))
        #expect(ink(down, false, true) > ink(down, true, true) * 1.5 && ink(down, true, false) > ink(down, false, false) * 1.5)
        #expect(ink(up, true, true) > ink(up, false, true) * 1.5 && ink(up, false, false) > ink(up, true, false) * 1.5)
        #expect(down.hotSpot == NSPoint(x: down.image.size.width / 2, y: down.image.size.height / 2))
    }

    @Test("변경의 띠 위에서는 손가락이다. 여백이어도 줄을 고르는 화살표가 아니다")
    func badges() throws {
        session.startHere()
        try session.run([EngineOperation("text.insert", ["at": "s1/p3@0", "text": "새로 쓴 말 "])])
        view.refresh(contentChanged: true)
        bench.resize(CGSize(width: 1240, height: 800))
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        try Screen.shoot(bench.window.workspace, "커서-번호")
        let band = try #require(view.reviewMarks.hits.first).rect
        let event = try #require(NSEvent.mouseEvent(with: .mouseMoved, location: view.convert(CGPoint(x: band.midX, y: band.midY), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 0, pressure: 0))
        view.mouseMoved(with: event)
        #expect(NSCursor.current == .pointingHand && view.hovered == nil)
    }

    @Test("머리말을 고치다 다른 쪽의 머리말로 옮겨도, 거기 놓인 그림의 커서와 누른 결과가 맞다")
    func headers() throws {
        try session.run([EngineOperation("page.break", ["at": "s1/p8"])])
        view.refresh(contentChanged: true)
        bench.resize(CGSize(width: 1240, height: 900))
        let paper = try #require(session.paper(ofPage: 0))
        #expect(session.enterRepeated(onPage: 0, at: CGPoint(x: paper.width - paper.right - 12, y: paper.top + 5)))
        let at = try #require(session.place?.caret)
        try session.run([EngineOperation("picture.insert", ["at": .string(at), "data": .string(Report.png), "width": "12mm", "height": "5mm"])])
        view.refresh(contentChanged: true)
        // 옆 쪽을 지나가며 본 뒤에 그 쪽의 머리말로 옮긴다.
        _ = try cursor(CGPoint(x: 300, y: 300), page: 1)
        #expect(session.enterRepeated(onPage: 1, at: CGPoint(x: paper.width - paper.right - 12, y: paper.top + 5)))
        view.refresh()
        let picture = try #require(session.geometry(ofPage: 1)?.objects.first { $0.kind == "picture" })
        #expect(try cursor(middle(picture.rect), page: 1) == .arrow)
        try click(middle(picture.rect), page: 1)
        #expect(session.context?.isObjectPicked == true)
    }

    @Test("고칠 수 없는 문서에서는 전처럼 글의 커서다")
    func locked() throws {
        view.isEditable = false
        let picture = try object(bench) { $0.object == Report.picture }
        #expect(try cursor(middle(picture.rect), page: picture.page) == .iBeam)
    }
}
