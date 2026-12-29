import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 두 번 눌러 속성 열기
@MainActor
struct DoubleClickTests {
    private let bench: Bench
    private var view: PageView { bench.page }
    private var session: EngineSession { bench.session }

    init() throws { bench = Bench(try Report.make()) }

    private func press(_ bench: Bench, _ point: CGPoint, page: Int = 0, times: Int, by moved: CGSize = .zero, _ modifiers: NSEvent.ModifierFlags = []) throws {
        let view = bench.page
        let at = view.viewRect(PagePlace(page: page, rect: CGRect(origin: point, size: .zero))).origin
        func event(_ type: NSEvent.EventType, _ at: CGPoint, _ clicks: Int) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(with: type, location: view.convert(at, to: nil), modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1))
        }
        for click in 1...times {
            view.mouseDown(with: try event(.leftMouseDown, at, click))
            let isLast = click == times && moved != .zero
            let end = isLast ? CGPoint(x: at.x + moved.width, y: at.y + moved.height) : at
            if isLast { view.mouseDragged(with: try event(.leftMouseDragged, end, click)) }
            view.mouseUp(with: try event(.leftMouseUp, end, click))
        }
        bench.window.refreshNow()
    }

    private func title(_ bench: Bench) -> String? { bench.window.dialog?.title }

    /// 한 번은 열지 않고, 두 번과 세 번은 창 하나를 연다. 문서는 바뀌지 않는다.
    private func check(_ name: String, _ point: CGPoint, page: Int = 0, opens expected: String?, in bench: Bench, table: String? = nil) throws {
        let recorded = bench.session.recorded
        for times in [1, 2, 3] {
            try bench.session.select(from: "s1/p1@0", to: "s1/p1@0")
            bench.page.refresh(scrollToCaret: false)
            bench.window.refreshNow()
            try press(bench, point, page: page, times: times)
            #expect(times == 1 ? title(bench) == nil : title(bench).map { $0 == expected || expected == Self.object && $0.hasSuffix("속성") && $0 != Self.table } == (expected != nil), "\(name) \(times)번: \(title(bench) ?? "없음")")
            if times > 1, let table { #expect(bench.session.context?.table == table, "\(name): \(bench.session.context?.table ?? "")") }
            #expect(bench.session.recorded == recorded, "\(name) \(times)번")
            bench.window.dialog?.close()
        }
    }

    private func table(_ bench: Bench, _ address: String = Report.table, page: Int = 0) throws -> PageGeometry.Table { try #require(bench.session.geometry(ofPage: page)?.tables.first { $0.table == address }) }
    private func object(_ bench: Bench, _ is_: (PageGeometry.Object) -> Bool) throws -> (page: Int, rect: CGRect) {
        let all = (0..<bench.session.pageCount).compactMap { page in bench.session.geometry(ofPage: page)?.objects.first(where: is_).map { (page, $0.rect) } }
        return try #require(all.first)
    }
    private static let (table, object) = ("표·셀 속성", "개체 속성")

    @Test("그림과 도형은 개체 속성, 글상자는 안으로, 수식과 차트도 개체 속성이다")
    func objects() throws {
        let picture = try object(bench) { $0.object == Report.picture }
        try check("그림", CGPoint(x: picture.rect.midX, y: picture.rect.midY), page: picture.page, opens: Self.object, in: bench)
        let shape = try object(bench) { $0.object == Report.box }
        try check("도형", CGPoint(x: shape.rect.midX, y: shape.rect.midY), page: shape.page, opens: Self.object, in: bench)
        let equation = Bench(try EngineSession(opening: fixture("equation.hwpx")))
        let own = try object(equation) { $0.kind == "equation" }
        try check("수식", CGPoint(x: own.rect.midX, y: own.rect.midY), page: own.page, opens: Self.object, in: equation)
        let report = Bench(try EngineSession(newDocument: "hwpx", template: "work-report"))
        if let chart = try? object(report, { $0.kind == "embedded" }) { try check("차트", CGPoint(x: chart.rect.midX, y: chart.rect.midY), page: chart.page, opens: Self.object, in: report) } else { Issue.record("차트가 없다: \(Set((0..<report.session.pageCount).flatMap { report.session.geometry(ofPage: $0)?.objects.map(\.kind) ?? [] }))") }
        // 글을 넣은 도형은 글상자다.
        try session.run([EngineOperation("shape.insert", ["at": "s1/p13", "kind": "text_box", "width": "40mm", "height": "15mm", "text": "글상자의 글"])])
        view.refresh(contentChanged: true)
        let box = try object(bench) { $0.kind == "text_box" && $0.object != Report.box }
        try press(bench, CGPoint(x: box.rect.midX, y: box.rect.midY), page: box.page, times: 2)
        #expect(title(bench) == nil && session.context?.isObjectPicked == false && session.place?.caret.contains("/o") == true, "\(String(describing: session.place))")
    }

    @Test("머리말 자리에 띄운 그림을 두 번 눌러도 그림 속성이고, 그 옆의 빈 머리말을 누르면 머리말로 들어간다")
    func overHeader() throws {
        try session.run([EngineOperation("picture.insert", ["at": "s1/p5", "data": .string(Report.png), "width": "30mm", "height": "12mm", "as_character": false])])
        view.refresh(contentChanged: true)
        let paper = try #require(session.paper(ofPage: 0))
        let own = try #require(session.geometry(ofPage: 0)?.objects.first { $0.object.hasPrefix("s1/p5") })
        try session.run([EngineOperation("object.format", ["object": .string(own.object), "set": ["wrap": "in_front_of_text", "vertical": ["from": "paper", "align": "start", "offset": .string("\(Int(paper.top) + 2)pt")]]])])
        view.refresh(contentChanged: true)
        let now = try #require(session.geometry(ofPage: 0)?.objects.first { $0.object == own.object }).rect
        try #require(now.maxY < paper.body.rect.minY + 20, "\(now)")
        try check("머리말 위의 그림", CGPoint(x: now.minX + 20, y: now.minY + 12), opens: Self.object, in: bench)
        #expect(view.repeatedKind == nil)
        try press(bench, CGPoint(x: now.maxX + 30, y: now.minY + 12), times: 2)
        #expect(view.repeatedKind != nil && title(bench) == nil)
    }

    @Test("표의 바깥 테두리 네 변과 안쪽 선은 표·셀 속성이고, 표 밖 3포인트에서 눌러도 그 표다. 칸의 글은 낱말을 고른다")
    func tables() throws {
        let own = try table(bench)
        let (left, right, top, bottom) = (own.rect.minX, own.rect.maxX, own.rect.minY, own.rect.maxY)
        let row = (own.rows[1].at + own.rows[2].at) / 2, column = (own.columns[1].at + own.columns[2].at) / 2 + 15
        let near = 3 / view.zoom
        for (name, point) in [
            ("왼쪽", CGPoint(x: left, y: row)), ("오른쪽", CGPoint(x: right, y: row)), ("위", CGPoint(x: column, y: top)), ("아래", CGPoint(x: column, y: bottom)), ("안쪽 세로", CGPoint(x: own.columns[1].at, y: row)), ("안쪽 가로", CGPoint(x: column, y: own.rows[1].at)),
            ("왼쪽 밖", CGPoint(x: left - near, y: row)), ("오른쪽 밖", CGPoint(x: right + near, y: row)), ("위 밖", CGPoint(x: column, y: top - near)), ("아래 밖", CGPoint(x: column, y: bottom + near)),
        ] { try check(name, point, opens: Self.table, in: bench, table: Report.table) }
        let word = try #require(session.areas(from: "\(Report.table)/r2c1/p1@0", to: "\(Report.table)/r2c1/p1@2").first).rect
        try press(bench, CGPoint(x: word.midX, y: word.midY), times: 2)
        #expect(title(bench) == nil && session.hasSelection)
        // 바깥 테두리를 한 번 누르고 끄는 것은 전과 같다. 두 번째를 누른 채 끌어도 표는 그대로다.
        for times in [1, 2] {
            let recorded = session.recorded
            try press(bench, CGPoint(x: left, y: row), times: times, by: CGSize(width: 40, height: 0))
            #expect(try session.recorded == recorded && table(bench) == own && title(bench) == nil, "\(times)번째에 끌기")
        }
        // 선을 빠르게 두 번 끌면 크기만 두 번 바뀐다.
        let line = CGPoint(x: own.columns[1].at, y: row)
        try press(bench, line, times: 1, by: CGSize(width: 20, height: 0))
        let now = try table(bench)
        try press(bench, CGPoint(x: now.columns[1].at, y: row), times: 2, by: CGSize(width: 20, height: 0))
        #expect(try title(bench) == nil && abs(table(bench).columns[1].at - own.columns[1].at - 40 / view.zoom) < 0.5)
        // ⌘이나 ⇧와 함께면 열지 않는다.
        for modifiers in [NSEvent.ModifierFlags.command, .shift] {
            try press(bench, CGPoint(x: left, y: row), times: 2, modifiers)
            #expect(title(bench) == nil)
        }
    }

    @Test("표 안의 표의 테두리는 안쪽 표, 표 안의 그림은 그림이다. 글 뒤에 깔린 그림 위의 글은 글이다")
    func nested() throws {
        try session.run([EngineOperation("table.create", ["at": .string("\(Report.table)/r3c2/p1"), "rows": 2, "columns": 2, "text": [["가", "나"], ["다", "라"]]])])
        view.refresh(contentChanged: true)
        let inner = try #require(session.geometry(ofPage: 0)?.tables.first { $0.table.hasPrefix(Report.table + "/") })
        try check("안쪽 표", CGPoint(x: inner.rect.minX, y: (inner.rows[0].at + inner.rows[1].at) / 2), opens: Self.table, in: bench, table: inner.table)
        try check("안쪽 표의 선", CGPoint(x: inner.columns[1].at, y: (inner.rows[0].at + inner.rows[1].at) / 2), opens: Self.table, in: bench, table: inner.table)
        try session.run([EngineOperation("picture.insert", ["at": .string("\(Report.table)/r2c4/p1"), "data": .string(Report.png), "width": "15mm", "height": "8mm"])])
        view.refresh(contentChanged: true)
        let picture = try object(bench) { $0.object.hasPrefix(Report.table + "/r2c4") && $0.kind != "table" }
        try check("칸의 그림", CGPoint(x: picture.rect.midX, y: picture.rect.midY), page: picture.page, opens: Self.object, in: bench)
    }

    @Test("줄여 봐도 칸의 가운데를 두 번 누르면 속성이 뜨지 않고, 선 위에서는 뜬다. 선을 오래 눌렀다 놓아도 커서가 거기로 간다")
    func smallAndSlow() throws {
        let own = try table(bench)
        let (middle, line) = ((own.rows[1].at + own.rows[2].at) / 2, own.columns[1].at)
        for zoom in [0.25, 0.5, 0.65, 1] as [CGFloat] {
            view.setZoom(zoom)
            // 빈 칸이라 글이 막아 주지 않는다.
            try press(bench, CGPoint(x: (own.columns[2].at + own.columns[3].at) / 2, y: middle), times: 2)
            #expect(title(bench) == nil && session.context?.table == own.table, "\(zoom)배의 칸 가운데: \(title(bench) ?? "")")
            try check("\(zoom)배의 선", CGPoint(x: line, y: middle), opens: Self.table, in: bench, table: own.table)
        }
        view.setZoom(1)
        try session.select(from: "s1/p1@0", to: "s1/p1@0")
        let at = view.convert(view.viewRect(PagePlace(page: 0, rect: CGRect(x: line, y: middle, width: 0, height: 0))).origin, to: nil)
        for (type, count) in [(NSEvent.EventType.leftMouseDown, 1), (.leftMouseUp, 0)] {
            let event = try #require(NSEvent.mouseEvent(with: type, location: at, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: count, pressure: 1))
            if type == .leftMouseDown { view.mouseDown(with: event) } else { view.mouseUp(with: event) }
        }
        #expect(session.context?.table == own.table && title(bench) == nil, "\(session.context?.table ?? "본문")")
    }

    @Test("고칠 수 없는 문서와 모양을 입혀 보는 동안에는 열지 않는다")
    func locked() throws {
        let own = try table(bench)
        let line = CGPoint(x: own.columns[1].at, y: (own.rows[1].at + own.rows[2].at) / 2)
        bench.window.present(.charShape)
        let trying = bench.window.dialog
        try press(bench, line, times: 2)
        #expect(bench.window.dialog === trying)
        trying?.close()
        view.isEditable = false
        try press(bench, line, times: 2)
        #expect(title(bench) == nil)
    }
}
