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
    private let old = (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing, TabDrag.isPressed, TabDrag.isEscaping, TabDrag.topmost)

    init() {
        _ = NSApplication.shared
        NSWindow.allowsAutomaticWindowTabbing = false
        Tabs.windows = { [unowned self] in MainActor.assumeIsolated { self.documents.compactMap { $0.windowControllers.first?.window } } }
        Tabs.candidates = { [] }
        TabDrag.isPressed = { [unowned self] in MainActor.assumeIsolated { self.isHeld } }
        TabDrag.isEscaping = { [unowned self] in MainActor.assumeIsolated { self.isEscaping } }
        TabDrag.topmost = { [unowned self] point, except in MainActor.assumeIsolated { Tabs.shown().first { !except.contains($0) && !self.covered && $0.frame.contains(point) } } }
    }

    private func end() {
        for own in documents { own.close() }
        (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing, TabDrag.isPressed, TabDrag.isEscaping, TabDrag.topmost) = old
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
    /// 목록의 줄에서 위로부터 이만큼 되는 화면의 자리
    private func row(_ index: Double, of own: NSWindow) -> NSPoint {
        let table = controller(own).workspace.sidebar.open.table
        return own.convertPoint(toScreen: table.convert(NSPoint(x: 60, y: index * OpenTable.rowHeight), to: nil))
    }
    private func sidebar(_ own: NSWindow) -> SidebarView { controller(own).workspace.sidebar }

    @Test("줄을 끌어 놓은 자리로 차례가 바뀌고, 보던 문서는 그대로다")
    func reordering() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라"], x: 0)
        #expect(sidebar(all[0]).place(atScreen: row(0.2, of: all[0])) == 0 && sidebar(all[0]).place(atScreen: row(0.7, of: all[0])) == 1 && sidebar(all[0]).place(atScreen: row(3.9, of: all[0])) == 4)
        for (from, to, wanted) in [(0, 2.0, ["나", "가", "다", "라"]), (0, 4.0, ["나", "다", "라", "가"]), (3, 0.1, ["라", "나", "다", "가"]), (1, 1.2, ["라", "나", "다", "가"]), (1, 1.8, ["라", "나", "다", "가"])] {
            TabDrag.begin(all[from], at: .zero)
            let index = try #require(sidebar(all[0]).place(atScreen: row(to, of: all[0])))
            #expect(TabDrag.drop(into: all[0], at: index))
            TabDrag.end(at: .zero, wasTaken: true)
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

    @Test("다른 윈도우의 사이드바에 놓으면 그 자리의 탭이 되어 보인다. 문서가 하나인 윈도우는 끄는 동안에만 목록을 보인다")
    func merging() throws {
        defer { end() }
        let (one, two) = (try open(["가", "나", "다"], x: 0), try open(["라"], x: 1200))
        let open = sidebar(two[0]).open
        #expect(open.isHidden)
        TabDrag.begin(one[1], at: .zero)
        let low = two[0].convertPoint(toScreen: NSPoint(x: 80, y: 60))
        sidebar(two[0]).receive(low)
        #expect(!open.isHidden && open.isReceiving && sidebar(two[0]).place(atScreen: low) == 1, "아래쪽에 놓으면 맨 뒤다")
        sidebar(two[0]).receive(nil)
        #expect(open.isHidden && !open.isReceiving)
        #expect(TabDrag.drop(into: two[0], at: 0))
        TabDrag.end(at: low, wasTaken: true)
        #expect(names(two[0]) == ["나", "라"] && Tabs.isShown(one[1]) && names(one[0]) == ["가", "다"])
        // 우리만의 형식이라 본문과 두컴 AI의 판은 받지 않는다.
        #expect(!controller(two[0]).workspace.registeredDraggedTypes.contains(TabDrag.type) && !controller(two[0]).pageView.registeredDraggedTypes.contains(TabDrag.type))
    }

    @Test("제목 막대를 끌어 다른 윈도우의 사이드바에 머물다 놓으면 합친다. 지나가기만 하거나 본문에 놓으면 그대로다")
    func titleBar() throws {
        defer { end() }
        let (one, two) = (try open(["가", "나"], x: 0), try open(["다"], x: 1200))
        let (list, body) = (row(1.1, of: one[0]), NSPoint(x: 500, y: 300))
        func drag(_ points: [(NSPoint, TimeInterval)]) {
            isHeld = true
            for (point, now) in points { TabDrag.step(two[0], at: point, now: now) }
            isHeld = false
            TabDrag.step(two[0], at: points.last!.0, now: points.last!.1)
            #expect(two[0].alphaValue == 1 && !sidebar(one[0]).open.isReceiving)
        }
        drag([(list, 0), (list, 0.1)])
        #expect(names(one[0]) == ["가", "나"], "머물지 않았다")
        // 다른 앱에 가려져 보이지 않는 사이드바에는 합치지 않는다.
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
        #expect(sidebar(one[0]).open.isReceiving && two[0].alphaValue < 1, "받을 자리가 비쳐 보인다")
        drag([(list, 0.6)])
        #expect(names(one[0]) == ["가", "다", "나"] && Tabs.isShown(two[0]))
    }
}
