import AppKit
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 열린 문서를 끌어 떼고 합치고 차례를 바꾼다. 포인터 대신 자리를 준다. 실제 끌기는 앱에서 따로 본다.
@MainActor
@Suite(.serialized)
final class TabDragTests {
    private var documents: [HancomDocument] = []
    private var (isHeld, isEscaping) = (false, false)
    /// 다른 앱이 화면을 덮고 있는가
    private var covered = false
    private let old = (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing, TabDrag.isPressed, TabDrag.isEscaping, TabDrag.topmost, TabBarView.canMove)

    init() {
        _ = NSApplication.shared
        NSWindow.allowsAutomaticWindowTabbing = false
        Tabs.windows = { [unowned self] in MainActor.assumeIsolated { self.documents.compactMap { $0.windowControllers.first?.window } } }
        Tabs.candidates = { [] }
        TabBarView.canMove = { _ in false }
        TabDrag.isPressed = { [unowned self] in MainActor.assumeIsolated { self.isHeld } }
        TabDrag.isEscaping = { [unowned self] in MainActor.assumeIsolated { self.isEscaping } }
        TabDrag.topmost = { [unowned self] point, except in MainActor.assumeIsolated { Tabs.shown().first { !except.contains($0) && !self.covered && $0.frame.contains(point) } } }
    }

    private func end() {
        for own in documents { own.close() }
        (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing, TabDrag.isPressed, TabDrag.isEscaping, TabDrag.topmost, TabBarView.canMove) = old
    }

    /// 이름마다 문서 하나. 함께 묶고 이 자리에 둔다.
    private func open(_ names: [String], x: CGFloat) throws -> [NSWindow] {
        var out: [NSWindow] = []
        for name in names {
            let url = try temporaryFolder().appending(path: "\(name).hwpx")
            try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
            let own = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
            own.recovery = nil
            own.makeWindowControllers()
            documents.append(own)
            let window = try #require(own.windowControllers.first?.window)
            window.setFrame(CGRect(x: x, y: 100, width: 1100, height: 600), display: false)
            if let last = out.last { Tabs.insert(window, after: last) }
            out.append(window)
        }
        out.forEach { controller($0).refreshNow(); controller($0).workspace.layoutSubtreeIfNeeded() }
        return out
    }

    private func controller(_ own: NSWindow) -> DocumentWindowController { own.windowController as! DocumentWindowController }
    private func names(_ own: NSWindow) -> [String] { Tabs.all(with: own).map { ($0.windowController?.document as? NSDocument)?.fileURL?.deletingPathExtension().lastPathComponent ?? "" } }
    private func bar(_ own: NSWindow) -> TabBarView { controller(own).workspace.tabs }
    /// 탭 줄에서 왼쪽부터 탭 이만큼이 되는 화면의 자리. 폭 1100이면 탭은 124에서 시작해 200씩이고 사이가 4다.
    private func spot(_ index: Double, of own: NSWindow) -> NSPoint { own.convertPoint(toScreen: bar(own).convert(NSPoint(x: 124 + index * 204, y: 20), to: nil)) }

    @Test("탭을 끌어 놓은 자리로 차례가 바뀌고, 보던 문서는 그대로다")
    func reordering() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라"], x: 0)
        #expect(bar(all[0]).place(atScreen: spot(0.2, of: all[0])) == 0 && bar(all[0]).place(atScreen: spot(0.7, of: all[0])) == 1 && bar(all[0]).place(atScreen: spot(3.9, of: all[0])) == 4)
        // 집의 위는 맨 앞이고, 줄의 남는 곳은 맨 뒤고, 줄의 아래는 받지 않는다.
        #expect(bar(all[0]).place(atScreen: spot(-0.3, of: all[0])) == 0 && bar(all[0]).place(atScreen: spot(4.5, of: all[0])) == 4 && bar(all[0]).place(atScreen: NSPoint(x: 400, y: 300)) == nil)
        for (from, to, wanted) in [(0, 2.0, ["나", "가", "다", "라"]), (0, 4.0, ["나", "다", "라", "가"]), (3, 0.1, ["라", "나", "다", "가"]), (1, 1.2, ["라", "나", "다", "가"]), (1, 1.8, ["라", "나", "다", "가"])] {
            TabDrag.begin(all[from], at: .zero)
            let index = try #require(bar(all[0]).place(atScreen: spot(to, of: all[0])))
            #expect(TabDrag.drop(into: all[0], at: index))
            TabDrag.end(at: .zero, wasTaken: true)
            controller(all[0]).workspace.layoutSubtreeIfNeeded()
            bar(all[0]).layoutSubtreeIfNeeded()
            #expect(names(all[0]) == wanted && Tabs.isShown(all[0]), "\(from) → \(to): \(names(all[0]))")
        }
    }

    @Test("밖에 놓으면 그 자리의 새 윈도우가 되고, 본문 위나 ⎋는 아무것도 바꾸지 않는다")
    func detaching() throws {
        defer { end() }
        let all = try open(["가", "나", "다"], x: 0)
        controller(all[1]).pageView.insertText("고친 글", replacementRange: NSRange(location: NSNotFound, length: 0))
        let recorded = controller(all[1]).session.recorded
        // 본문 위
        TabDrag.begin(all[1], at: NSPoint(x: 50, y: 600))
        TabDrag.end(at: NSPoint(x: 400, y: 300), wasTaken: false)
        #expect(names(all[0]) == ["가", "나", "다"])
        // ⎋: 단추가 눌린 채 끝난다.
        for (held, escaping) in [(true, false), (false, true)] {
            (isHeld, isEscaping) = (held, escaping)
            TabDrag.begin(all[1], at: NSPoint(x: 50, y: 600))
            TabDrag.end(at: NSPoint(x: 1150, y: 400), wasTaken: false)
            #expect(names(all[0]) == ["가", "나", "다"])
        }
        (isHeld, isEscaping) = (false, false)
        TabDrag.begin(all[1], at: NSPoint(x: 50, y: 600))
        TabDrag.end(at: NSPoint(x: 1150, y: 650), wasTaken: false)
        #expect(names(all[0]) == ["가", "다"] && names(all[1]) == ["나"])
        // 다른 앱에 가려진 두컴 윈도우 위에 놓은 것은 밖에 놓은 것이다.
        covered = true
        TabDrag.begin(all[2], at: NSPoint(x: 50, y: 600))
        TabDrag.end(at: NSPoint(x: 400, y: 300), wasTaken: false)
        #expect(names(all[0]) == ["가"] && names(all[2]) == ["다"])
        #expect(controller(all[1]).session.recorded == recorded && documents[1].isDocumentEdited && controller(all[1]).session.state?.canUndo == true, "닫았다 다시 연 것이 아니다")
    }

    @Test("뗀 윈도우는 화면 안에 들어온다")
    func staysOnScreen() {
        defer { end() }
        let screen = CGRect(x: 0, y: 40, width: 1440, height: 830)
        #expect(Tabs.held(CGRect(x: 1300, y: 500, width: 1240, height: 700), in: screen) == CGRect(x: 200, y: 170, width: 1240, height: 700))
        #expect(Tabs.held(CGRect(x: -500, y: -300, width: 800, height: 600), in: screen) == CGRect(x: 0, y: 40, width: 800, height: 600))
        #expect(Tabs.held(CGRect(x: 10, y: 10, width: 2000, height: 1200), in: screen) == screen)
    }

    @Test("다른 윈도우의 탭 줄에 놓으면 그 자리의 탭이 되어 보인다. 끄는 동안에는 들어갈 자리가 벌어진다")
    func merging() throws {
        defer { end() }
        let (one, two) = (try open(["가", "나", "다"], x: 0), try open(["라"], x: 1200))
        let host = bar(two[0])
        func x() throws -> CGFloat { try #require(host.cell(ObjectIdentifier(controller(two[0])))).frame.minX }
        #expect(try !host.isReceiving && x() == 124)
        TabDrag.begin(one[1], at: .zero)
        host.receive(spot(0.2, of: two[0]))
        #expect(try host.isReceiving && x() == 328, "한 탭만큼 비켜선다")
        #expect(host.place(atScreen: spot(0.2, of: two[0])) == 0, "벌어져도 자리가 흔들리지 않는다")
        host.receive(spot(3, of: two[0]))
        #expect(try x() == 124 && host.place(atScreen: spot(3, of: two[0])) == 1)
        host.receive(nil)
        #expect(try !host.isReceiving && x() == 124)
        #expect(TabDrag.drop(into: two[0], at: 0))
        TabDrag.end(at: spot(0.2, of: two[0]), wasTaken: true)
        #expect(names(two[0]) == ["나", "라"] && Tabs.isShown(one[1]) && names(one[0]) == ["가", "다"])
        // 우리만의 형식이라 본문과 두컴 AI의 판과 사이드바는 받지 않는다.
        #expect(!controller(two[0]).workspace.registeredDraggedTypes.contains(TabDrag.type) && !controller(two[0]).pageView.registeredDraggedTypes.contains(TabDrag.type) && !controller(two[0]).workspace.sidebar.registeredDraggedTypes.contains(TabDrag.type))
    }

    @Test("맨 윗줄의 빈 곳을 끌어 다른 윈도우의 탭 줄에 머물다 놓으면 합친다. 지나가기만 하거나 본문에 놓으면 그대로다")
    func titleBar() throws {
        defer { end() }
        let (one, two) = (try open(["가", "나"], x: 0), try open(["다"], x: 1200))
        let (list, body) = (spot(1.1, of: one[0]), NSPoint(x: 500, y: 300))
        func drag(_ points: [(NSPoint, TimeInterval)]) {
            isHeld = true
            for (point, now) in points { TabDrag.step(two[0], at: point, now: now) }
            isHeld = false
            TabDrag.step(two[0], at: points.last!.0, now: points.last!.1)
            #expect(two[0].alphaValue == 1 && !bar(one[0]).isReceiving)
        }
        drag([(list, 0), (list, 0.1)])
        #expect(names(one[0]) == ["가", "나"], "머물지 않았다")
        // 다른 앱에 가려져 보이지 않는 줄에는 합치지 않는다.
        covered = true
        drag([(list, 0), (list, 0.5)])
        #expect(names(one[0]) == ["가", "나"])
        covered = false
        drag([(list, 0), (list, 0.5), (body, 0.6)])
        #expect(names(one[0]) == ["가", "나"], "본문에 놓았다")
        // ⎋를 누른 뒤에 놓으면 그만둔 것이다.
        isHeld = true
        TabDrag.step(two[0], at: list, now: 0)
        TabDrag.step(two[0], at: list, now: 0.5)
        isEscaping = true
        TabDrag.step(two[0], at: list, now: 0.6)
        (isHeld, isEscaping) = (false, false)
        TabDrag.step(two[0], at: list, now: 0.7)
        #expect(names(one[0]) == ["가", "나"] && two[0].alphaValue == 1)
        isHeld = true
        TabDrag.step(two[0], at: list, now: 0)
        TabDrag.step(two[0], at: list, now: 0.5)
        #expect(bar(one[0]).isReceiving && two[0].alphaValue < 1, "받을 자리가 비쳐 보인다")
        drag([(list, 0.6)])
        #expect(names(one[0]) == ["가", "다", "나"] && Tabs.isShown(two[0]))
    }

    @Test("끄는 동안 받을 윈도우나 끄는 문서가 닫혔거나 시트가 붙었으면 합치지 않는다")
    func closedWhileDragging() throws {
        defer { end() }
        let (one, two, three) = (try open(["가", "나"], x: 0), try open(["다"], x: 1200), try open(["라", "마"], x: 2400))
        // 끌던 탭이 닫혔다.
        TabDrag.begin(three[0], at: .zero)
        let gone = three[0]
        documents.first { $0.windowControllers.first?.window === gone }?.close()
        #expect(!TabDrag.drop(into: one[0], at: 0) && names(one[0]) == ["가", "나"])
        TabDrag.end(at: NSPoint(x: 9000, y: 9000), wasTaken: false)
        // 머무는 동안 받을 곳에 시트가 붙었다.
        let list = spot(1.1, of: one[0])
        func hover() {
            isHeld = true
            TabDrag.step(two[0], at: list, now: 0)
            TabDrag.step(two[0], at: list, now: 0.5)
            #expect(bar(one[0]).isReceiving)
            isHeld = false
        }
        hover()
        let sheet = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 200, height: 100), styleMask: [.titled], backing: .buffered, defer: true)
        // 화면에 없는 윈도우에는 시트가 붙지 않는다.
        one[0].orderFront(nil)
        one[0].beginSheet(sheet)
        for _ in 0..<100 where one[0].attachedSheet == nil { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) }
        #expect(one[0].attachedSheet === sheet)
        TabDrag.step(two[0], at: list, now: 0.6)
        #expect(names(one[0]) == ["가", "나"] && names(two[0]) == ["다"] && two[0].alphaValue == 1 && !bar(one[0]).isReceiving)
        one[0].endSheet(sheet)
        // 받을 윈도우가 닫혔다.
        hover()
        documents.filter { own in one.contains { $0 === own.windowControllers.first?.window } }.forEach { $0.close() }
        TabDrag.step(two[0], at: list, now: 0.7)
        #expect(names(two[0]) == ["다"] && two[0].alphaValue == 1)
    }

    @Test("⎋로 그만두면 끌려고 누르기 전에 보던 문서로 돌아오고, 떼면 잡은 자리가 위에서 재어 포인터 아래에 온다")
    func escapingAndGrip() throws {
        defer { end() }
        let all = try open(["가", "나", "다"], x: 0)
        Tabs.select(all[2])
        TabDrag.begin(all[2], at: NSPoint(x: 200, y: 680), from: all[0])
        isEscaping = true
        TabDrag.end(at: NSPoint(x: 1500, y: 400), wasTaken: false)
        isEscaping = false
        #expect(Tabs.isShown(all[0]) && names(all[0]) == ["가", "나", "다"])
        let corner = NSPoint(x: 300, y: 720)
        Tabs.detach(all[2], to: corner)
        #expect(NSScreen.main != nil || (all[2].frame.minX == corner.x && all[2].frame.maxY == corner.y))
    }
}
