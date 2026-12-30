import AppKit
import DesignSystem
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 종이 위의 줄 띠
@MainActor
@Suite(.serialized)
struct ReviewMarksTests {
    /// 이 문단들의 문서를 고친 뒤 처음과 견준다. 줄 하나가 문단 하나다.
    private func compared(_ lines: [String], _ edit: (EngineSession) throws -> Void) throws -> Bench {
        let session = try EngineSession(newDocument: "hwpx")
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string(lines.joined(separator: "\n"))])])
        session.startHere()
        let bench = Bench(session, view: ViewOptions(sidebar: true))
        bench.resize(CGSize(width: 1240, height: 860))
        try edit(session)
        bench.page.refresh(contentChanged: true)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        return bench
    }
    private func run(_ session: EngineSession, _ name: String, _ params: [String: JSONValue]) throws { try session.run([EngineOperation(name, params)]) }

    /// 이 점의 색. 종이의 흰색에서 얼마나 떨어졌는가로 본다.
    private struct Paper {
        let image: NSBitmapImageRep
        let view: PageView
        @MainActor func color(_ point: CGPoint) -> (r: CGFloat, g: CGFloat, b: CGFloat) {
            let at = CGPoint(x: point.x - view.visibleRect.minX, y: point.y - view.visibleRect.minY)
            let own = image.colorAt(x: Int(at.x * 2), y: Int(at.y * 2))!.usingColorSpace(.sRGB)!
            return (own.redComponent, own.greenComponent, own.blueComponent)
        }
        @MainActor func isGreen(_ point: CGPoint) -> Bool { let own = color(point); return own.g > own.r + 0.04 && own.g > own.b + 0.02 }
        @MainActor func isRed(_ point: CGPoint) -> Bool { let own = color(point); return own.r > own.g + 0.3 && own.r > own.b + 0.3 }
        @MainActor func isWhite(_ point: CGPoint) -> Bool { let own = color(point); return min(own.r, own.g, own.b) > 0.98 }
    }
    private func paper(_ bench: Bench, _ name: String = "띠") throws -> Paper {
        let view = bench.page
        let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(view.visibleRect.width * 2), pixelsHigh: Int(view.visibleRect.height * 2), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        image.size = view.visibleRect.size
        view.cacheDisplay(in: view.visibleRect, to: image)
        try Screen.shoot(bench.window.workspace, name)
        return Paper(image: image, view: view)
    }
    private func line(_ bench: Bench, _ at: String) throws -> CGRect { bench.page.viewRect(try #require(bench.session.areas(from: "\(at)@0", to: "\(at)@3").first)) }

    @Test("바뀐 줄은 폭 전체가 초록이고 옆에 띠가 있다. 밀려 내려간 줄과 바뀌지 않은 줄은 희다. 문단이 빠진 자리에는 빨간 선이 있다")
    func rows() throws {
        let bench = try compared(["첫째 문단이다", "둘째 문단이다", "셋째 문단이다", "넷째 문단이다", "다섯째 문단이다"]) {
            try run($0, "text.replace", ["find": ["text": "둘째"], "replace": "바뀐"])
            try run($0, "para.delete", ["from": "s1/p4", "to": "s1/p4"])
        }
        let own = try paper(bench, "띠-줄")
        let body = try #require(bench.session.paper(ofPage: 0)?.body.rect)
        let right = bench.page.viewRect(PagePlace(page: 0, rect: body)).maxX - 6
        let (first, second, third, fourth) = (try line(bench, "s1/p1"), try line(bench, "s1/p2"), try line(bench, "s1/p3"), try line(bench, "s1/p4"))
        #expect(own.isGreen(CGPoint(x: right, y: second.midY)) && own.isGreen(CGPoint(x: second.minX - 7.5, y: second.midY)))
        for other in [first, third, fourth] { #expect(own.isWhite(CGPoint(x: other.minX + 300, y: other.midY)) && own.isWhite(CGPoint(x: other.minX - 7.5, y: other.midY)), "\(other) \(own.color(CGPoint(x: right, y: other.midY))) \(own.color(CGPoint(x: other.minX - 7.5, y: other.midY)))") }
        // 바뀐 낱말은 더 진하다.
        let word = own.color(CGPoint(x: second.minX + 1, y: second.minY + 1)), rest = own.color(CGPoint(x: right, y: second.minY + 1))
        #expect(word.r < rest.r - 0.08)
        // 빠진 문단의 선은 다음 문단의 위에 온 폭으로 있다.
        #expect(own.isRed(CGPoint(x: fourth.minX + 200, y: fourth.minY)) && own.isRed(CGPoint(x: right - 2, y: fourth.minY)))
    }

    @Test("새 문단은 바탕 한 겹이고, 빠지기만 한 줄은 칠하지 않고 빨간 선과 띠만, 모양만 바뀐 문단은 회색 띠만 있다")
    func kinds() throws {
        let bench = try compared(["첫째 문단이다", "값이 매우 큰 문단이다", "셋째 문단이다", "넷째 문단이다"]) {
            try run($0, "text.insert", ["at": "s1/p1@7", "text": "\n온통 새 문단"])
            try run($0, "text.replace", ["find": ["text": "매우 "], "replace": ""])
            try run($0, "para.format", ["from": "s1/p5", "to": "s1/p5", "set": ["alignment": "right"]])
        }
        let own = try paper(bench, "띠-갈래")
        let (new, cut) = (try line(bench, "s1/p2"), try line(bench, "s1/p3"))
        let shades = [own.color(CGPoint(x: new.minX + 1, y: new.minY + 1)), own.color(CGPoint(x: new.minX + 300, y: new.minY + 1))]
        #expect(abs(shades[0].r - shades[1].r) < 0.02 && own.isGreen(CGPoint(x: new.minX + 300, y: new.midY)))
        #expect(own.isWhite(CGPoint(x: cut.minX + 300, y: cut.midY)) && own.isRed(CGPoint(x: cut.minX - 7.5, y: cut.midY)))
        let look = try #require(bench.session.comparisonMarks(onPages: 0...0).first { $0.kind == .look })
        let bar = try #require(bench.page.reviewMarks.hits.first { $0.id == look.id }).rect
        let gray = own.color(CGPoint(x: bar.midX, y: bar.midY))
        #expect(abs(gray.r - gray.g) < 0.06 && gray.r < 0.7 && look.rows.isEmpty)
    }

    @Test("띠를 누르면 그곳이 골라지고 초점은 그대로다. 바로 옆의 여백과 ⇧누르기는 줄을 고르고, 글을 누르면 커서가 간다")
    func pressing() throws {
        let bench = try compared(["첫째 문단이다", "둘째 문단이다", "셋째 문단이다"]) { try run($0, "text.replace", ["find": ["text": "둘째"], "replace": "바뀐"]) }
        let (view, pane) = (bench.page, bench.window.workspace.sidebar.compare)
        _ = try paper(bench)
        let band = try #require(view.reviewMarks.hits.first).rect
        let on = CGPoint(x: band.midX, y: band.midY)
        #expect(Press.at(on, in: view).press == .change(id: pane.spots[0].id))
        #expect(Press.at(on, extending: true, in: view).press == .content)
        for x in [band.minX - 1, band.maxX + 1] { #expect(Press.at(CGPoint(x: x, y: band.midY), in: view).press == .margin, "\(x)") }
        let text = try line(bench, "s1/p2")
        #expect(Press.at(CGPoint(x: text.midX, y: text.midY), in: view).press == .content)
        bench.window.window?.makeFirstResponder(pane.table)
        #expect(pane.opened == nil)
        view.mouseDown(with: try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: view.convert(on, to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
        #expect(pane.opened == pane.spots[0].id && bench.window.window?.firstResponder === pane.table && bench.window.workspace.compareBar.told.hasSuffix("바뀐 곳 1 / 1"))
    }

    @Test("그림이나 빈 표만 넣은 줄은 초록 띠만 있고 그림에 색을 얹지 않는다. 띠를 누르거나 올리면 무엇을 넣었는지 말한다", arguments: ["표 추가", "그림 추가"])
    func objects(_ told: String) throws {
        let bench = try compared(["첫째 문단이다", "둘째 문단이다", "셋째 문단이다"]) {
            if told == "표 추가" { try run($0, "table.create", ["at": "s1/p2@2", "rows": 2, "columns": 2]) } else { try run($0, "picture.insert", ["at": "s1/p2@2", "data": .string(Report.png), "width": "30mm", "height": "20mm"]) }
        }
        let own = try paper(bench, "띠-\(told)")
        let marks = bench.page.reviewMarks
        let band = try #require(marks.hits.first).rect
        #expect(own.isGreen(CGPoint(x: band.midX, y: band.midY)))
        #expect(own.isWhite(CGPoint(x: band.maxX + 300, y: band.midY + 5)))
        let place = try #require(marks.place(at: CGPoint(x: band.midX, y: band.midY), in: bench.page))
        #expect(marks.place(at: CGPoint(x: band.maxX + 100, y: band.midY), in: bench.page) == nil)
        bench.window.peeker.show(place, .hover)
        #expect(bench.window.peeker.panel?.descendants(DiffLines.self).first?.lines.map(\.text) == [told])
        bench.window.peeker.hide()
    }

    @Test("칸의 띠는 보이기만 한다. 표의 경계를 잡는 것과 겹치지 않는다")
    func cells() throws {
        let session = try Report.make()
        session.startHere()
        let bench = Bench(session, view: ViewOptions(sidebar: true))
        bench.resize(CGSize(width: 1240, height: 860))
        try run(session, "text.rewrite", ["at": .string("\(Report.table)/r2c2/p1"), "text": "검토 중"])
        try run(session, "table.insert_rows", ["table": .string(Report.table), "row": 3, "count": 1])
        bench.page.refresh(contentChanged: true)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        let own = try paper(bench, "띠-칸")
        #expect(bench.page.reviewMarks.hits.isEmpty)
        let (cell, beside) = (try line(bench, "\(Report.table)/r2c2/p1"), try line(bench, "\(Report.table)/r2c1/p1"))
        #expect(own.isGreen(CGPoint(x: cell.maxX + 20, y: cell.midY)) && own.isWhite(CGPoint(x: beside.maxX + 20, y: beside.midY)))
    }

    @Test("고른 칸의 번호가 표의 경계에 걸쳐도 경계는 끌린다. 커서와 누른 결과가 같고, 경계를 벗어난 번호를 누르면 그곳이 골라진다")
    func numberOnBorder() throws {
        let session = try Report.make()
        session.startHere()
        let bench = Bench(session, view: ViewOptions(sidebar: true))
        bench.resize(CGSize(width: 1240, height: 860))
        try run(session, "text.rewrite", ["at": .string("\(Report.table)/r2c2/p1"), "text": "검토 중"])
        bench.page.refresh(contentChanged: true)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        bench.window.openDifference(bench.window.workspace.sidebar.compare.spots[0])
        bench.settle()
        let view = bench.page
        _ = try paper(bench, "띠-번호와 경계")
        let badge = try #require(view.reviewMarks.badges.first).rect
        let edge = try #require(bench.session.geometry(ofPage: 0)?.tables.first { $0.table == Report.table }).columns.map { view.viewRect(PagePlace(page: 0, rect: CGRect(x: $0.at, y: 0, width: 0, height: 0))).minX }.min { abs($0 - badge.midX) < abs($1 - badge.midX) }
        let line = CGPoint(x: try #require(edge), y: badge.midY)
        #expect(badge.contains(line))
        func event(_ type: NSEvent.EventType, _ at: CGPoint) throws -> NSEvent { try #require(NSEvent.mouseEvent(with: type, location: view.convert(at, to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: type == .mouseMoved ? 0 : 1, pressure: 1)) }
        view.mouseMoved(with: try event(.mouseMoved, line))
        #expect(NSCursor.current == .resizeLeftRight)
        let count = session.recorded
        view.mouseDown(with: try event(.leftMouseDown, line))
        view.mouseDragged(with: try event(.leftMouseDragged, CGPoint(x: line.x - 20, y: line.y)))
        view.mouseUp(with: try event(.leftMouseUp, CGPoint(x: line.x - 20, y: line.y)))
        #expect(session.recorded == count + 1, "경계를 끌어도 칸의 너비가 그대로다")
        // 바뀐 곳이 많거나 기계가 느리면 다시 세는 것을 미룬다. 종이의 번호는 새것이고 목록은 아직 옛것이다. 그때 눌러도 목록에서 골라진다.
        bench.window.comparing?.cost = 1
        view.undo(nil)
        bench.settle()
        _ = try paper(bench)
        let side = CGPoint(x: badge.maxX + 2, y: badge.midY)
        view.mouseMoved(with: try event(.mouseMoved, side))
        #expect(NSCursor.current == .pointingHand && bench.window.owesCount)
        view.mouseDown(with: try event(.leftMouseDown, side))
        let pane = bench.window.workspace.sidebar.compare
        _ = try paper(bench)
        #expect(pane.opened == pane.spots[0].id && Press.at(side, in: view).press == .change(id: pane.spots[0].id))
    }

    @Test("새로 넣은 표에서도 칸의 띠는 누를 곳이 아니다. 어느 확대에서도 글을 누르면 커서가 간다", arguments: [0.5, 1, 3])
    func texts(_ zoom: Double) throws {
        let long = String(repeating: "꽉 찬 줄의 글 ", count: 40)
        let bench = try compared(["첫째 문단이다", long, "지울 문단", long, "끝 문단이다"]) {
            try run($0, "para.delete", ["from": "s1/p3", "to": "s1/p3"])
            try run($0, "text.replace", ["find": ["text": "첫째 "], "replace": ""])
            try run($0, "table.create", ["at": "s1/p1@3", "rows": 2, "columns": 2, "text": [["가", "나"], ["다", "라"]]])
        }
        let view = bench.page
        view.setZoom(zoom)
        view.scroll(.zero)
        bench.settle()
        _ = try paper(bench, "띠-\(zoom)")
        let marks = bench.session.comparisonMarks(onPages: 0...0)
        #expect(marks.contains { !$0.isInCell && $0.rows.contains(where: \.isInside) } && !view.reviewMarks.hits.isEmpty)
        // 보이는 글마다 양 끝의 글자를 누른다.
        for own in try #require(bench.session.geometry(ofPage: 0)).text where own.width > 1 {
            let rect = view.viewRect(PagePlace(page: 0, rect: own.rect))
            for x in [rect.minX + 1, rect.midX, rect.maxX - 1] {
                for y in [rect.minY + 0.5, rect.midY, rect.maxY - 0.5] {
                    let press = Press.at(CGPoint(x: x, y: y), in: view).press
                    if case .change = press { Issue.record("\(zoom)배에서 글 위의 \(x), \(y)가 표시를 누른다") }
                }
            }
        }
    }

    @Test("키 큰 줄이 섞여도 바뀌지 않은 줄에는 띠가 이어지지 않는다")
    func tall() {
        let lines = [CGRect(x: 100, y: 0, width: 300, height: 10), CGRect(x: 100, y: 110, width: 300, height: 140), CGRect(x: 100, y: 256, width: 300, height: 10)]
        #expect(ReviewMarks.bars(lines, isInCell: false, zoom: 1).map(\.height) == [10, 156])
    }

    @Test("거의 모두 다른 파일에서는 띠만 있다")
    func unrelated() throws {
        let bench = try compared(["첫째 문단이다", "둘째 문단이다"]) { try run($0, "text.replace", ["find": ["text": "둘째"], "replace": "바뀐"]) }
        bench.page.reviewMarks.isQuiet = true
        let own = try paper(bench, "띠-조용히")
        let text = try line(bench, "s1/p2")
        #expect(own.isWhite(CGPoint(x: text.minX + 300, y: text.midY)) && own.isGreen(CGPoint(x: text.minX - 7.5, y: text.midY)))
    }
}
