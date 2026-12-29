import AppKit
import DoocomKit
import Testing

@testable import DoocomApp

/// 두 쪽 나란히 놓기와 한 쪽씩 넘기기
@MainActor
struct PageRowsTests {
    /// 앞에 빈 줄을 넣어 표와 그림이 둘째 쪽(짝의 오른쪽)에 오게 한 보고서
    private func report(_ lines: Int = 22, size: CGSize = CGSize(width: 1500, height: 900)) throws -> Bench {
        let session = try Report.make()
        try session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": .string((1...lines).map { "\($0)째 줄" }.joined(separator: "\n") + "\n")])])
        let bench = Bench(session)
        bench.resize(size)
        return bench
    }

    private func mouse(_ type: NSEvent.EventType, _ point: CGPoint, in bench: Bench, clicks: Int = 1) throws -> NSEvent {
        try #require(NSEvent.mouseEvent(with: type, location: bench.page.convert(point, to: nil), modifierFlags: [], timestamp: 0, windowNumber: bench.window.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1))
    }

    @Test("1-2, 3-4로 나란히 놓고, 홀수면 마지막은 왼쪽에 혼자 선다. 크기가 다르면 위를 맞춘다")
    func pairs() throws {
        let bench = try report()
        let page = bench.page
        let last = "s1/p\(bench.session.paragraphs.filter { $0.at.wholeMatch(of: /s1\/p\d+/) != nil }.count)"
        try bench.session.run([EngineOperation("section.split", ["at": .string(last)])])
        try bench.session.run([EngineOperation("page.setup", ["at": .string("s2/p1"), "set": ["landscape": true]])])
        page.refresh(contentChanged: true)
        let alone = page.pageFrames
        bench.window.perform("view.pages.two")
        let own = page.pageFrames
        try #require(own.count == alone.count && own.count >= 3)
        #expect(own[0].minY == own[1].minY && own[1].minX == own[0].maxX + PageView.gap && own[2].minY > own[1].maxY)
        #expect(zip(own, alone).allSatisfy { abs($0.width / $1.width - page.zoom / 1.25) < 10 }, "크기는 배율만 따른다")
        // 짝의 가운데가 화면의 가운데다.
        #expect(abs((own[0].minX + own[1].maxX) / 2 - page.bounds.width / 2) <= 1)
        if own.count % 2 == 1, let single = own.last { #expect(abs(single.maxX + PageView.gap / 2 - page.bounds.width / 2) <= 1, "짝의 왼쪽 자리다") }
        for (index, frame) in own.enumerated() {
            for spot in [CGPoint(x: frame.minX + 2, y: frame.minY + 2), CGPoint(x: frame.midX, y: frame.midY), CGPoint(x: frame.maxX - 2, y: frame.maxY - 2)] { #expect(page.pagePoint(spot).page == index) }
        }
        // 쪽의 사이는 가까운 쪽, 바깥은 그 줄의 끝 쪽이다.
        #expect(page.pagePoint(CGPoint(x: own[0].maxX + 5, y: own[0].midY)).page == 0 && page.pagePoint(CGPoint(x: own[1].minX - 5, y: own[0].midY)).page == 1)
        #expect(page.pagePoint(CGPoint(x: page.bounds.maxX - 1, y: own[0].midY)).page == 1 && page.pagePoint(CGPoint(x: 1, y: own[0].midY)).page == 0)
        #expect(bench.window.preferences.view.spread, "새 창이 따른다")
        bench.window.perform("view.pages.one")
        #expect(page.pageFrames.map(\.minY) == alone.map(\.minY) && !bench.window.preferences.view.spread)
    }

    @Test("오른쪽 쪽의 글과 표의 경계와 그림의 손잡이가 누른 그 자리이고, 왼쪽 쪽에서 끌어 고른다")
    func hands() throws {
        let bench = try report()
        let (page, session) = (bench.page, bench.session)
        bench.window.perform("view.pages.two")
        page.fit(.page)
        let geometry = try #require(session.geometry(ofPage: 1))
        let table = try #require(geometry.tables.first)
        // 칸의 글
        let cell = CGPoint(x: (table.columns[0].at + table.columns[1].at) / 2, y: (table.rows[1].at + table.rows[2].at) / 2)
        let place = { (point: CGPoint) in page.viewRect(PagePlace(page: 1, rect: CGRect(origin: point, size: .zero))).origin }
        page.mouseDown(with: try mouse(.leftMouseDown, place(cell), in: bench))
        page.mouseUp(with: try mouse(.leftMouseUp, place(cell), in: bench))
        #expect(session.place?.caret.contains("/t1/r2c1/") == true, "\(String(describing: session.place))")
        // 표의 경계
        let border = place(CGPoint(x: table.columns[1].at, y: table.rows[0].at + 5))
        #expect(Press.at(border, in: page).page == 1)
        page.mouseDown(with: try mouse(.leftMouseDown, border, in: bench))
        page.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: border.x + 20 * page.zoom, y: border.y), in: bench))
        page.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: border.x + 20 * page.zoom, y: border.y), in: bench))
        let moved = try #require(session.geometry(ofPage: 1)?.tables.first)
        #expect(abs(moved.columns[1].at - table.columns[1].at - 20) < 1.5, "\(moved.columns[1].at) \(table.columns[1].at)")
        // 그림의 오른쪽 아래 손잡이
        let picture = try #require(session.geometry(ofPage: 1)?.objects.first { $0.object.contains("/o") && $0.rect.width > 100 })
        #expect(session.selectObject(onPage: 1, at: CGPoint(x: picture.rect.midX, y: picture.rect.midY)))
        page.refresh(scrollToCaret: false)
        bench.window.refreshNow()
        let knob = place(CGPoint(x: picture.rect.maxX, y: picture.rect.maxY))
        page.mouseDown(with: try mouse(.leftMouseDown, knob, in: bench))
        page.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: knob.x - 30 * page.zoom, y: knob.y - 15 * page.zoom), in: bench))
        page.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: knob.x - 30 * page.zoom, y: knob.y - 15 * page.zoom), in: bench))
        let small = try #require(session.geometry(ofPage: 1)?.objects.first { $0.object == picture.object })
        #expect(abs(picture.rect.width - small.rect.width - 30) < 3, "\(picture.rect) \(small.rect)")
        // 왼쪽 쪽의 글에서 오른쪽 쪽의 글로 끈다.
        let from = CGPoint(x: page.pageFrames[0].minX + 200 * page.zoom, y: page.pageFrames[0].minY + 200 * page.zoom)
        page.mouseDown(with: try mouse(.leftMouseDown, from, in: bench))
        let to = page.viewRect(try #require(session.paragraphs.first { $0.page == 2 }.flatMap { try? caret(session, $0.at) }))
        page.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: to.midX + 20, y: to.midY), in: bench))
        page.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: to.midX + 20, y: to.midY), in: bench))
        #expect(!session.selectionAreas(on: 0).isEmpty && !session.selectionAreas(on: 1).isEmpty)
    }

    private func caret(_ session: EngineSession, _ at: String) throws -> PagePlace {
        let before = session.place
        try session.select(from: at, to: at)
        defer { if let before { try? session.select(from: before.from, to: before.to) } }
        return session.caret
    }

    @Test("폭 맞춤과 쪽 맞춤은 짝의 크기로 재고 창을 따라간다. 직접 확대하면 풀린다")
    func fits() throws {
        let bench = try report()
        let (page, scroll) = (bench.page, bench.window.workspace.scroll)
        func shown() -> CGRect { page.pageFrames[0].union(page.pageFrames[1]) }
        bench.window.perform("view.pages.two")
        bench.window.perform("view.zoom.width")
        #expect(abs(shown().width + PageView.gap * 2 - scroll.contentSize.width) < 2 || page.zoom == 2, "\(shown()) \(scroll.contentSize)")
        bench.window.perform("view.zoom.page")
        for size in [CGSize(width: 1500, height: 700), CGSize(width: 900, height: 900), CGSize(width: 1300, height: 1000)] {
            bench.resize(size)
            let (own, room) = (shown(), scroll.contentSize)
            #expect(own.width + PageView.gap * 2 <= room.width + 1 && own.height + PageView.gap * 2 <= room.height + 1, "\(size) \(own) \(room)")
            #expect(abs(own.width + PageView.gap * 2 - room.width) < 2 || abs(own.height + PageView.gap * 2 - room.height) < 2, "한쪽은 꽉 찬다 \(size)")
        }
        bench.window.refreshNow()
        #expect(bench.window.preferences.fit == .page && CommandTable["view.zoom.page"].check?(bench.window.state) == .on)
        page.setZoom(1)
        #expect(page.fit == .none && bench.window.preferences.fit == .none)
    }

    @Test("배치를 바꿔도 읽던 글이 제자리에 있고, 모든 쪽 보기에서 고르면 본문으로 돌아온다. 창을 되살리면 그 배치다")
    func keepsPlace() throws {
        let bench = try report(400)
        let page = bench.page
        page.setZoom(1)
        page.scroll(CGPoint(x: 0, y: page.pageFrames[6].minY + 100))
        let middle = { page.pagePoint(CGPoint(x: page.visibleRect.midX, y: page.visibleRect.midY)) }
        let before = middle()
        for id in ["view.pages.two", "view.pages.one"] as [CommandID] {
            bench.window.perform(id)
            #expect(page.visibleRect.intersects(page.pageFrames[before.page]), "\(id)")
            #expect(abs(page.viewRect(PagePlace(page: before.page, rect: CGRect(origin: before.point, size: .zero))).minY - page.visibleRect.midY) < 10, "\(id)")
        }
        bench.window.perform("view.pages.all")
        #expect(CommandTable["view.pages.one"].check?(bench.window.stateNow) == .off)
        bench.window.perform("view.pages.two")
        #expect(!bench.window.options.allPages && page.isSpread && page.visibleRect.intersects(page.pageFrames[before.page]))
        page.fit(.page)
        let coder = NSKeyedArchiver(requiringSecureCoding: false)
        bench.window.encodeRestorableState(with: coder)
        coder.finishEncoding()
        let next = try report(400)
        let decoder = try NSKeyedUnarchiver(forReadingFrom: coder.encodedData)
        decoder.requiresSecureCoding = false
        next.window.restoreState(with: decoder)
        #expect(next.page.isSpread && next.page.fit == .page && next.page.visibleRect.intersects(next.page.pageFrames[before.page]))
        // 0.4까지 적은 설정은 그대로 읽는다.
        let name = "doocom-fit-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        store.set(false, forKey: "fitsWidth")
        #expect(Preferences(store: store).fit == .none)
        store.set(true, forKey: "fitsWidth")
        #expect(Preferences(store: store).fit == .width)
        Preferences(store: store).fit = .page
        #expect(Preferences(store: store).fit == .page)
    }

    @Test("두 쪽의 모습. 줄 번호, 조판 부호, 눈금자가 옆 쪽을 덮지 않는다")
    func looks() throws {
        for (look, appearance) in Screen.appearances {
            let bench = try report()
            bench.window.window?.appearance = NSAppearance(named: appearance)
            for id in ["view.pages.two", "view.line-numbers", "view.marks", "view.bare-lines"] as [CommandID] { bench.window.perform(id) }
            bench.page.fit(.page)
            bench.settle()
            try Screen.shoot(bench.window.workspace, "두 쪽-\(look)")
        }
    }

    @Test("긴 문서에서 두 쪽을 놓아도 글자 하나를 치고 그리는 시간이 한 쪽일 때의 두 배를 넘지 않는다")
    func typingTime() throws {
        let bench = try report(6600)
        let page = bench.page
        page.fit(.page)
        func typed() -> Double {
            let map = page.bitmapImageRepForCachingDisplay(in: page.visibleRect)!
            var all: [Double] = []
            for _ in 0..<12 {
                let start = Date.now
                page.insertText("가", replacementRange: NSRange(location: NSNotFound, length: 0))
                page.cacheDisplay(in: page.visibleRect, to: map)
                all.append(Date.now.timeIntervalSince(start))
            }
            return all.sorted()[6]
        }
        try bench.pick(.caret("s1/p3300"))
        let one = typed()
        bench.window.perform("view.pages.two")
        let two = typed()
        print("글자 하나: \(bench.session.pageCount)쪽, 한 쪽 \(one), 두 쪽 \(two)")
        #expect(two < one * 2 + 0.01)
    }
}
