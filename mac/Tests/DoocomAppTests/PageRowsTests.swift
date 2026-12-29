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

    @Test("한 쪽씩 볼 때는 창과 배율이 어떻든 이웃한 쪽이 보이지 않고, 창 크기를 바꿔도 보던 쪽이다")
    func pagedAlone() throws {
        for spread in [false, true] {
            let bench = try report(400)
            let page = bench.page
            if spread { bench.window.perform("view.pages.two") }
            bench.window.perform("view.pages.scroll")
            #expect(CommandTable["view.pages.scroll"].check?(bench.window.state) == .off && bench.window.preferences.view.paged)
            bench.window.go(toPage: 12)
            func alone(_ note: String) { #expect(page.visiblePages == Array(page.rows[page.row(ofPage: 12)]), "\(note): \(page.visiblePages)") }
            for size in [CGSize(width: 1500, height: 900), CGSize(width: 900, height: 1200), CGSize(width: 1500, height: 520), CGSize(width: 1500, height: 900)] {
                bench.resize(size)
                alone("\(size)")
                for zoom in [0.25, 0.6, 1, 2.5] {
                    page.setZoom(zoom)
                    alone("\(size) \(zoom)")
                    // 어디로 굴려도 이 쪽 안이다.
                    for y in [-500, 0, 300, 5000] as [CGFloat] {
                        let clip = bench.window.workspace.scroll.contentView
                        clip.scroll(to: clip.constrainBoundsRect(CGRect(origin: CGPoint(x: clip.bounds.minX, y: clip.bounds.minY + y), size: clip.bounds.size)).origin)
                        #expect(page.visiblePages.allSatisfy(page.rows[page.row(ofPage: 12)].contains), "\(size) \(zoom) \(y): \(page.visiblePages)")
                    }
                }
                page.fit(.width)
                alone("\(size) 폭 맞춤")
                page.fit(.page)
                alone("\(size) 쪽 맞춤")
            }
            // 다시 이어 굴리면 그 쪽이 제자리에 있다.
            bench.window.perform("view.pages.scroll")
            #expect(page.visiblePages.contains(12))
        }
    }

    @Test("모든 쪽 보기에서 '연속 스크롤'을 누르면 꺼져 보이던 것이 켜진다")
    func scrollFromAllPages() throws {
        for paged in [false, true] {
            let bench = Bench(try EngineSession(opening: fixture("typing.hwpx")), view: { var own = ViewOptions(); own.paged = paged; return own }())
            bench.window.perform("view.pages.all")
            bench.window.refreshNow()
            #expect(CommandTable["view.pages.scroll"].check?(bench.window.state) == .off)
            bench.window.perform("view.pages.scroll")
            bench.window.refreshNow()
            #expect(CommandTable["view.pages.scroll"].check?(bench.window.state) == .on && !bench.window.options.allPages)
        }
    }

    @Test("코드가 하는 이동은 모두 그 쪽을 연다: 치기, 되돌리기, 찾아가기, Page Up과 Down, 곳 보기")
    func pagedMoves() throws {
        let bench = try report(400)
        let (page, session) = (bench.page, bench.session)
        page.fit(.page)
        bench.window.perform("view.pages.scroll")
        func shows(_ number: Int, _ note: String) { #expect(page.visiblePages == [number] && session.caret.page == number, "\(note): \(page.visiblePages) \(session.caret.page)") }
        // 쪽의 끝에서 줄을 바꿔 다음 쪽으로 넘어간다.
        let last = try #require(session.paragraphs.last { $0.page == 1 })
        try session.select(from: "\(last.at)@3", to: "\(last.at)@3")
        page.refresh()
        shows(0, "첫 쪽")
        page.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        shows(1, "치기")
        bench.window.go(toPage: 9)
        shows(9, "찾아가기")
        page.undo(nil)
        #expect(session.touched(near: 0...session.pageCount).contains { page.visiblePages.contains($0.page) }, "되돌린 곳이 보인다")
        bench.window.go(toPage: 9)
        for (selector, number) in [(#selector(NSResponder.pageDown(_:)), 10), (#selector(NSResponder.pageDown(_:)), 11), (#selector(NSResponder.pageUp(_:)), 10)] {
            let before = session.caret.rect.midY
            page.doCommand(by: selector)
            shows(number, "\(selector)")
            #expect(abs(session.caret.rect.midY - before) < 60, "그 쪽의 같은 높이다")
        }
        // 크게 보면 칸의 안에서 먼저 간다.
        page.setZoom(2)
        page.doCommand(by: #selector(NSResponder.pageDown(_:)))
        #expect(page.visiblePages == [10])
        for _ in 0..<8 where page.visiblePages == [10] { page.doCommand(by: #selector(NSResponder.pageDown(_:))) }
        shows(11, "끝까지 간 뒤")
        page.fit(.page)
        page.doCommand(by: #selector(NSResponder.moveToEndOfDocument(_:)))
        shows(session.pageCount - 1, "문서의 끝")
        page.doCommand(by: #selector(NSResponder.pageDown(_:)))
        shows(session.pageCount - 1, "더 갈 쪽이 없다")
        page.doCommand(by: #selector(NSResponder.moveToBeginningOfDocument(_:)))
        page.doCommand(by: #selector(NSResponder.pageUp(_:)))
        shows(0, "문서의 처음")
        let far = try #require(session.paragraphs.first { $0.page == 8 })
        bench.window.go(to: far.at, far.at)
        shows(7, "곳 보기")
        // 모든 쪽 보기에 다녀와도 그 쪽이다.
        bench.window.perform("view.pages.all")
        bench.window.leaveAllPages()
        #expect(page.visiblePages == [7])
        let coder = NSKeyedArchiver(requiringSecureCoding: false)
        bench.window.encodeRestorableState(with: coder)
        coder.finishEncoding()
        let decoder = try NSKeyedUnarchiver(forReadingFrom: coder.encodedData)
        decoder.requiresSecureCoding = false
        let next = try report(400)
        next.window.restoreState(with: decoder)
        #expect(next.page.cells.isOn && next.page.visiblePages == [7])
    }

    @Test("두 쪽을 크게 보다 넘기면 보이는 쪽에 커서가 놓이고, 홀로 남은 마지막 쪽도 보인다. 크기가 다른 쪽이면 다시 맞춘다")
    func pagedLarge() throws {
        let bench = try report(400)
        let (page, session) = (bench.page, bench.session)
        bench.window.perform("view.pages.two")
        bench.window.perform("view.pages.scroll")
        page.setZoom(3)
        bench.window.go(toPage: 2)
        let right = page.pageFrames[3]
        page.scroll(CGPoint(x: right.maxX - page.visibleRect.width, y: right.minY))
        #expect(page.visiblePages == [3])
        // 휠로 넘겨 커서와 다른 곳을 본다.
        page.turn(to: 2)
        #expect(page.visiblePages == [5])
        page.doCommand(by: #selector(NSResponder.pageDown(_:)))
        #expect(page.visiblePages.contains(session.caret.page), "\(page.visiblePages) \(session.caret.page)")
        // 홀수 쪽 문서의 마지막은 왼쪽에 홀로 있다.
        if session.pageCount.isMultiple(of: 2) { try session.run([EngineOperation("page.break", ["at": .string(session.paragraphs.last!.at)])]); page.refresh(contentChanged: true) }
        #expect(!session.pageCount.isMultiple(of: 2))
        page.setZoom(3)
        page.scroll(CGPoint(x: page.pageFrames[3].maxX - page.visibleRect.width, y: page.visibleRect.minY))
        page.turn(to: page.cells.all.count - 1)
        #expect(page.visiblePages == [session.pageCount - 1], "\(page.visiblePages)")
        // 뒤의 구역이 큰 종이다.
        let own = try report(400)
        own.window.perform("view.pages.scroll")
        own.window.perform("view.zoom.page")
        let far = try #require(own.session.paragraphs.first { $0.page == 5 })
        try own.session.run([EngineOperation("section.split", ["at": .string(far.at)])])
        try own.session.run([EngineOperation("page.setup", ["at": "s2/p1", "set": ["paper": "a3"]])])
        own.page.refresh(contentChanged: true)
        own.page.turn(to: 0)
        let small = own.page.zoom
        let large = try #require(own.page.pageFrames.indices.first { own.session.pageSize($0) != own.session.pageSize(0) })
        own.page.turn(to: large)
        #expect(own.page.zoom < small && own.page.pageFrames[large].height <= own.page.visibleRect.height + 1, "\(own.page.zoom) \(small)")
        own.page.turn(to: 0)
        #expect(abs(own.page.zoom - small) < 0.001)
    }

    @Test("화면보다 큰 쪽도 Page Down이 건너뛰지 않고 위부터 보이며, 커서와 다른 쪽을 보고 있었으면 보던 쪽에서 센다")
    func pagedKeys() throws {
        let bench = try report(400)
        let (page, session) = (bench.page, bench.session)
        page.fit(.width)
        bench.window.perform("view.pages.scroll")
        bench.window.go(toPage: 4)
        func press(_ down: Bool) { page.doCommand(by: down ? #selector(NSResponder.pageDown(_:)) : #selector(NSResponder.pageUp(_:))) }
        func seen() -> (page: Int, top: CGFloat, bottom: CGFloat) { (page.visiblePages[0], page.visibleRect.minY - page.pageFrames[page.visiblePages[0]].minY, page.visibleRect.maxY - page.pageFrames[page.visiblePages[0]].minY) }
        var last = seen()
        for _ in 0..<12 {
            press(true)
            let now = seen()
            #expect(now.page == last.page ? now.top <= last.bottom : now.page == last.page + 1 && now.top <= 0 && last.bottom >= page.pageFrames[last.page].height, "건너뛴 곳이 있다: \(last) → \(now)")
            #expect(page.visibleRect.intersects(page.viewRect(session.caret).insetBy(dx: -1, dy: 0)), "커서가 보인다")
            last = now
        }
        for _ in 0..<12 {
            press(false)
            let now = seen()
            #expect(now.page == last.page ? now.bottom >= last.top : now.page == last.page - 1 && now.bottom >= page.pageFrames[now.page].height, "거꾸로도 같다: \(last) → \(now)")
            last = now
        }
        // 커서는 첫 쪽에 두고 다른 쪽을 본다.
        page.fit(.page)
        try bench.pick(.caret("s1/p1"))
        page.refresh()
        page.turn(to: 9)
        press(true)
        #expect(page.visiblePages == [10] && session.caret.page == 10)
        try bench.pick(.caret("s1/p1"))
        page.turn(to: page.rows.count - 1)
        press(true)
        #expect(page.visiblePages == [page.rows.count - 1] && session.caret.page == page.rows.count - 1, "마지막 쪽에서 첫 쪽으로 튀지 않는다")
        // 판이 가린 만큼 굴리는 것도 이 쪽 안이다.
        page.turn(to: 5)
        page.scroll(by: -100)
        page.scroll(by: 5000)
        #expect(page.visiblePages == [5])
    }

    @Test("모든 쪽 보기에 다녀오거나 창을 되살릴 때 화면의 크기가 달라져도 보던 쪽이다")
    func pagedReturns() throws {
        let bench = try report(400, size: CGSize(width: 1100, height: 1000))
        let page = bench.page
        for id in ["view.pages.two", "view.pages.scroll", "view.zoom.page"] as [CommandID] { bench.window.perform(id) }
        bench.window.go(toPage: 8)
        bench.window.perform("view.pages.all")
        bench.window.perform("view.pages.one")
        #expect(page.visiblePages == [8], "\(page.visiblePages)")
        bench.window.perform("view.pages.two")
        #expect(page.visiblePages == [8, 9])
        bench.window.perform("view.pages.all")
        bench.resize(CGSize(width: 1100, height: 700))
        bench.window.leaveAllPages()
        #expect(page.visiblePages == [8, 9], "\(page.visiblePages)")
        bench.resize(CGSize(width: 1100, height: 1100))
        let coder = NSKeyedArchiver(requiringSecureCoding: false)
        bench.window.encodeRestorableState(with: coder)
        coder.finishEncoding()
        let next = try report(400, size: CGSize(width: 1100, height: 700))
        let decoder = try NSKeyedUnarchiver(forReadingFrom: coder.encodedData)
        decoder.requiresSecureCoding = false
        next.window.restoreState(with: decoder)
        #expect(next.page.visiblePages == [8, 9], "\(next.page.visiblePages)")
    }

    @Test("새로 시작한 한 번에 한 칸만 넘긴다. 미끄러지는 것과 휠을 빨리 돌린 것은 넘기지 않는다")
    func turning() throws {
        let bench = try report(400)
        let page = bench.page
        page.fit(.page)
        bench.window.perform("view.pages.scroll")
        bench.window.go(toPage: 5)
        func push(_ y: CGFloat, _ phase: NSEvent.Phase, _ momentum: NSEvent.Phase = [], at time: TimeInterval = 0) -> Bool { page.turns(by: CGPoint(x: 0, y: y), phase, momentum, at: time) }
        // 세게 민 한 번
        _ = push(-2, .began)
        for _ in 0..<20 { #expect(push(-40, .changed)) }
        _ = push(0, .ended)
        for _ in 0..<40 { #expect(push(-90, [], .changed)) }
        #expect(page.visiblePages == [6])
        // 조금 건드린 것은 넘기지 않는다.
        _ = push(-2, .began)
        _ = push(-8, .changed)
        _ = push(0, .ended)
        #expect(page.visiblePages == [6])
        _ = push(5, .began)
        for _ in 0..<5 { _ = push(30, .changed) }
        #expect(page.visiblePages == [5])
        // 휠: 빨리 돌리면 한 칸, 쉬었다 돌리면 또 한 칸
        for at in 0..<30 { #expect(push(-10, [], at: 100 + Double(at) * 0.03)) }
        #expect(page.visiblePages == [6])
        #expect(push(-10, [], at: 101.5))
        #expect(page.visiblePages == [7])
        // 화면보다 큰 쪽은 안에서 굴리고, 끝에 닿은 그 몸짓으로는 넘기지 않는다.
        page.setZoom(2)
        page.turn(to: 7)
        #expect(!push(-2, .began) && !push(-40, .changed))
        page.scroll(CGPoint(x: 0, y: page.cells.all[7].top + page.cells.all[7].height - 1))
        page.turn(to: 7, atEnd: true)
        #expect(push(-40, .changed) && push(-400, .changed) && page.visiblePages == [7])
        _ = push(-2, .began)
        _ = push(-40, .changed)
        #expect(page.visiblePages == [8] && abs(page.visibleRect.minY - page.cells.all[8].top) < 1, "새 쪽의 위부터다")
        _ = push(2, .began)
        _ = push(40, .changed)
        #expect(page.visiblePages == [7] && abs(page.visibleRect.maxY - page.cells.all[7].top - page.cells.all[7].height) < 1, "뒤로 가면 아래부터다")
        // 끝에서 시작해도 손을 떼지 않고 위로 갔다 돌아오면, 끝에 다시 닿아도 넘기지 않는다.
        page.turn(to: 7, atEnd: true)
        _ = push(-2, .began)
        page.scroll(CGPoint(x: 0, y: page.visibleRect.minY - 200))
        #expect(!push(20, .changed) && !push(-30, .changed) && page.visiblePages == [7])
        page.turn(to: 7, atEnd: true)
        #expect(push(-60, .changed) && page.visiblePages == [7])
        // 옆으로 미는 것과, 이어 굴리는 보기는 그대로 굴린다.
        #expect(!page.turns(by: CGPoint(x: -30, y: -2), .changed, [], at: 0))
        bench.window.perform("view.pages.scroll")
        #expect(!push(-40, .began))
    }

    @Test("스크롤 막대를 잡으면 그 자리의 쪽으로 가고, 끌어 고르다 끝에 머물면 다음 쪽으로 넘어간다")
    func pagedHands() throws {
        let bench = try report(400)
        let (page, session) = (bench.page, bench.session)
        page.fit(.page)
        bench.window.perform("view.pages.scroll")
        let scroller = try #require(bench.window.workspace.scroll.verticalScroller as? HeldScroller)
        let clip = bench.window.workspace.scroll.contentView
        scroller.isHeld = true
        clip.scroll(to: clip.constrainBoundsRect(CGRect(origin: CGPoint(x: 0, y: page.cells.all[9].top - 100), size: clip.bounds.size)).origin)
        scroller.isHeld = false
        #expect(page.visiblePages == [9])
        bench.window.go(toPage: 3)
        let frame = page.pageFrames[3]
        page.mouseDown(with: try mouse(.leftMouseDown, CGPoint(x: frame.midX, y: frame.midY), in: bench))
        let below = try mouse(.leftMouseDragged, CGPoint(x: frame.midX, y: page.visibleRect.maxY + 5), in: bench)
        page.mouseDragged(with: below)
        #expect(page.visiblePages == [3], "바로 넘어가지 않는다")
        #expect(session.selectionAreas(on: 4).isEmpty, "보이지 않는 다음 쪽의 글은 고르지 않는다")
        // 넘어간 뒤의 첫 사건이 글을 고른다. 그것이 언제 오는지는 기계의 빠르기에 달렸다.
        for _ in 0..<500 where session.selectionAreas(on: 4).isEmpty { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) }
        #expect(page.visiblePages == [4] && !session.selectionAreas(on: 4).isEmpty)
        page.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: page.pageFrames[4].midX, y: page.pageFrames[4].midY), in: bench))
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.6))
        #expect(page.visiblePages == [4], "놓은 뒤에는 넘어가지 않는다")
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
