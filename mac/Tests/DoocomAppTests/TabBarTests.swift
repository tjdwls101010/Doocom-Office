import AppKit
@testable import DesignSystem
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 맨 윗줄의 탭. 자리와 누름은 이 윈도우의 좌표로 준다. 실제 포인터는 앱에서 따로 본다.
@MainActor
@Suite(.serialized)
final class TabBarTests {
    private var documents: [HancomDocument] = []
    private let old = (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing, DocumentWindowController.popUp, TitleBar.action, TabBarView.canMove, TabBarView.next, TabBarView.pointer)

    init() {
        _ = NSApplication.shared
        NSWindow.allowsAutomaticWindowTabbing = false
        Tabs.windows = { [unowned self] in MainActor.assumeIsolated { self.documents.compactMap { $0.windowControllers.first?.window } } }
        Tabs.candidates = { [] }
        TabBarView.canMove = { _ in false }
        // 누른 뒤의 사건. 없으면 누르고 만 것이다.
        TabBarView.next = { nil }
    }

    private func end() {
        for own in documents { own.close() }
        (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing, DocumentWindowController.popUp, TitleBar.action, TabBarView.canMove, TabBarView.next, TabBarView.pointer) = old
    }

    /// 이름마다 문서 하나를 한 윈도우의 탭으로 연다. 마지막 것이 아니라 첫 것이 보인다.
    private func open(_ names: [String], width: CGFloat = 1240) throws -> [HancomDocument] {
        var out: [HancomDocument] = []
        for name in names {
            let url = try temporaryFolder().appending(path: "\(name).hwpx")
            try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
            let own = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
            own.recovery = nil
            own.makeWindowControllers()
            documents.append(own)
            // GitHub의 화면은 768로 낮다. 위가 넘치면 macOS가 윈도우를 옮겨 포인터의 자리가 어긋난다.
            window(own).setFrame(CGRect(x: 0, y: 100, width: width, height: 600), display: false)
            if let last = out.last { Tabs.insert(window(own), after: window(last)) }
            out.append(own)
        }
        settle(out)
        return out
    }

    private func settle(_ all: [HancomDocument]) { for own in all where !own.windowControllers.isEmpty { controller(own).refreshNow(); controller(own).workspace.layoutSubtreeIfNeeded(); bar(own).layoutSubtreeIfNeeded() } }
    private func controller(_ own: NSDocument) -> DocumentWindowController { own.windowControllers.first as! DocumentWindowController }
    private func window(_ own: NSDocument) -> DocumentWindow { controller(own).window as! DocumentWindow }
    private func bar(_ own: NSDocument) -> TabBarView { controller(own).workspace.tabs }
    private func id(_ own: NSDocument) -> ObjectIdentifier { ObjectIdentifier(controller(own)) }
    private func cell(_ own: NSDocument, in shown: NSDocument) throws -> TabCell { try #require(bar(shown).cell(id(own)), "줄에 없다") }
    private func names(_ own: NSDocument) -> [String] { bar(own).documents.map(\.name) }
    private func isShown(_ own: NSDocument) -> Bool { Tabs.isShown(window(own)) }
    private func type(_ text: String, _ own: NSDocument) { controller(own).pageView.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0)) }
    private func wait(until isDone: () -> Bool) { for _ in 0..<300 where !isDone() { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) } }

    private func event(_ kind: NSEvent.EventType, _ view: NSView, at point: CGPoint? = nil, clicks: Int = 1, flags: NSEvent.ModifierFlags = []) throws -> NSEvent {
        let at = view.convert(point ?? CGPoint(x: view.bounds.midX, y: view.bounds.midY), to: nil)
        return try #require(NSEvent.mouseEvent(with: kind, location: at, modifierFlags: flags, timestamp: 0, windowNumber: view.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1))
    }

    /// 그 자리에서 눌리는 것을 누른다. 가려졌거나 눌리지 않으면 드러난다.
    private func click(_ view: NSView, at point: CGPoint? = nil, clicks: Int = 1, flags: NSEvent.ModifierFlags = []) throws {
        let frame = try #require(view.window?.contentView?.superview)
        let at = view.convert(point ?? CGPoint(x: view.bounds.midX, y: view.bounds.midY), to: nil)
        let hit = try #require(frame.hitTest(frame.convert(at, from: nil)), "아무것도 눌리지 않는다")
        if let button = hit as? NSButton { return button.press() }
        hit.mouseDown(with: try event(.leftMouseDown, view, at: point, clicks: clicks, flags: flags))
    }

    @Test("탭 줄은 맨 윗줄에 있고, 집과 문서들과 +가 겹치지 않게 놓인다. 문서가 하나여도 있다")
    func standing() throws {
        defer { end() }
        let one = try open(["보고서"])
        #expect(names(one[0]) == ["보고서"] && bar(one[0]).frame == CGRect(x: 0, y: 0, width: 1240, height: 40) && !bar(one[0]).isHidden)
        #expect(window(one[0]).titleVisibility == .hidden && window(one[0]).title == "보고서.hwpx", "윈도우 메뉴와 Dock은 제목을 읽는다")
        let all = try open(["가", "나", "다"])
        let shown = bar(all[0])
        let parts = shown.subviews.filter { !$0.isHidden }.sorted { $0.frame.minX < $1.frame.minX }
        #expect(parts.count == 5 && parts[0] is HomeTab && parts[0].frame.minX == 84, "신호등의 오른쪽 끝은 72다")
        for (left, right) in zip(parts, parts.dropFirst()) { #expect(left.frame.maxX + 4 == right.frame.minX) }
        #expect(parts.allSatisfy { $0.frame.midY == 20 })
        // 집 124부터 200씩, 사이는 4
        #expect(try all.map { try cell($0, in: all[0]).frame.minX } == [124, 328, 532] && cell(all[0], in: all[0]).isChosen && !cell(all[1], in: all[0]).isChosen)
        // 전체 화면에서는 신호등이 숨어 왼쪽으로 당긴다.
        shown.hidesLights = true
        shown.layoutSubtreeIfNeeded()
        #expect(try cell(all[0], in: all[0]).frame.minX == 52)
    }

    @Test("뒤의 탭은 누르는 순간 보이고, 앞에 없는 윈도우에서도 첫 누름이 먹는다. 새 줄은 떠난 줄과 같은 모습이다")
    func picking() throws {
        defer { end() }
        let all = try open(["가", "나", "다"])
        #expect(try bar(all[0]).acceptsFirstMouse(for: nil) && cell(all[1], in: all[0]).close.acceptsFirstMouse(for: nil))
        let before = try all.map { try cell($0, in: all[0]).frame }
        try click(try cell(all[2], in: all[0]))
        #expect(isShown(all[2]) && window(all[2]).firstResponder === controller(all[2]).pageView)
        bar(all[2]).layoutSubtreeIfNeeded()
        #expect(try all.map { try cell($0, in: all[2]).frame } == before && cell(all[2], in: all[2]).isChosen)
        // 가운데 단추는 닫는다.
        bar(all[2]).otherMouseUp(with: try event(.otherMouseUp, try cell(all[0], in: all[2])))
        #expect(!all[0].windowControllers.isEmpty, "가운데 단추가 아니면 아니다")
        var home = 0
        bar(all[2]).onHome = { home += 1 }
        try click(try #require(bar(all[2]).subviews.first { $0 is HomeTab }))
        #expect(home == 1)
    }

    @Test("뒤의 탭에서 이름을 바꾸고 고치고 저장하면 앞의 줄에 바로 나온다")
    func telling() throws {
        defer { end() }
        let all = try open(["가", "나"])
        type("고친 글", all[1])
        controller(all[1]).refreshNow()
        #expect(bar(all[0]).documents[1].mark == .unsaved && bar(all[0]).documents[0].mark == nil)
        #expect(try cell(all[1], in: all[0]).accessibilityLabel() == "나, 저장하지 않음, 2개 가운데 2번째")
        all[1].updateChangeCount(.changeCleared)
        controller(all[1]).refreshNow()
        #expect(bar(all[0]).documents[1].mark == nil)
        let new = try #require(all[1].fileURL).deletingLastPathComponent().appending(path: "라.hwpx")
        all[1].fileURL = new
        controller(all[1]).refreshNow()
        #expect(names(all[0]) == ["가", "라"] && bar(all[0]).documents[1].detail.contains("라.hwpx"))
    }

    @Test("닫기는 고른 탭과 마우스를 올린 탭에 나오고, 상태가 있으면 마우스를 올리기 전에는 상태가 보인다")
    func closeButton() throws {
        defer { end() }
        let all = try open(["가", "나"])
        let (chosen, other) = (try cell(all[0], in: all[0]), try cell(all[1], in: all[0]))
        func settle() { for own in [chosen, other] { own.layoutSubtreeIfNeeded() } }
        func marks(_ own: TabCell) -> Bool { own.showsMark }
        #expect(!chosen.close.isHidden && other.close.isHidden)
        bar(all[0]).mouseMoved(with: try event(.mouseMoved, other))
        settle()
        #expect(!other.close.isHidden && other.isOver && !chosen.isOver)
        type("고친 글", all[0])
        controller(all[0]).refreshNow()
        settle()
        #expect(chosen.close.isHidden && marks(chosen), "저장하지 않은 것이 가려지지 않는다")
        bar(all[0]).mouseMoved(with: try event(.mouseMoved, chosen))
        settle()
        #expect(!chosen.close.isHidden && !marks(chosen) && other.close.isHidden)
        bar(all[0]).mouseExited(with: try event(.mouseMoved, chosen))
        settle()
        #expect(chosen.close.isHidden && marks(chosen))
    }

    @Test("마우스로 닫으면 포인터가 줄을 떠날 때까지 폭이 그대로라 다음 닫기가 같은 자리에 온다. 앞의 탭을 닫아 다른 윈도우가 나와도 같다")
    func holding() throws {
        defer { end() }
        // 폭은 1000이다. 앞의 탭을 닫거나 시트가 붙으면 macOS가 윈도우를 화면 안으로 줄이는데, GitHub의 화면은 1024다. 탭의 자리 832에 일곱이면 고른 것이 140, 나머지는 (832 − 140 − 24) ÷ 6 = 111
        let all = try open(["가", "나", "다", "라", "마", "바", "사"], width: 1000)
        #expect(try cell(all[1], in: all[0]).frame.width == 111)
        let at = try cell(all[1], in: all[0]).close.convert(CGPoint(x: 9, y: 9), to: bar(all[0]))
        func close(in shown: NSDocument) throws { try click(bar(shown), at: at) }
        let pointer = window(all[0]).convertPoint(toScreen: bar(all[0]).convert(at, to: nil))
        TabBarView.pointer = { pointer }
        bar(all[0]).mouseMoved(with: try event(.mouseMoved, bar(all[0]), at: at))
        bar(all[0]).layoutSubtreeIfNeeded()
        try close(in: all[0])
        #expect(all[1].windowControllers.isEmpty && names(all[0]) == ["가", "다", "라", "마", "바", "사"])
        bar(all[0]).layoutSubtreeIfNeeded()
        #expect(try cell(all[2], in: all[0]).frame.width == 111 && cell(all[2], in: all[0]).frame.contains(at), "다음 탭이 포인터 아래로 온다")
        // 포인터를 움직이지 않고 또 누르면 그것도 닫힌다. 골라지거나 이름 칸이 열리지 않는다.
        try click(bar(all[0]), at: at, clicks: 2)
        #expect(all[2].windowControllers.isEmpty && names(all[0]) == ["가", "라", "마", "바", "사"] && isShown(all[0]) && bar(all[0]).naming == nil)
        // 앞의 탭을 닫는다.
        try cell(all[0], in: all[0]).close.press()
        let next = try #require(all.first { !$0.windowControllers.isEmpty && isShown($0) })
        bar(next).layoutSubtreeIfNeeded()
        #expect(try all[0].windowControllers.isEmpty && cell(next, in: next).frame.width == 140 && cell(#require(all.last), in: next).frame.width == 111)
        #expect(next !== all[0])
        bar(next).mouseExited(with: try event(.mouseMoved, bar(next)))
        bar(next).layoutSubtreeIfNeeded()
        #expect(try cell(next, in: next).frame.width == 200, "줄을 떠나면 푼다")
    }

    @Test("저장할지 묻게 되거나, 글쇠로 닫거나, 윈도우의 폭이 바뀌면 지키던 폭을 바로 푼다")
    func releasing() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라", "마", "바", "사"], width: 1000)
        func width() throws -> CGFloat { bar(all[0]).layoutSubtreeIfNeeded(); return try cell(all[6], in: all[0]).frame.width }
        #expect(try width() == 111)
        // 마우스로 닫는 것은 포인터가 줄에 있는 것이다.
        let inside = window(all[0]).convertPoint(toScreen: bar(all[0]).convert(CGPoint(x: 400, y: 20), to: nil))
        TabBarView.pointer = { inside }
        try cell(all[1], in: all[0]).close.press()
        #expect(try width() == 111)
        type("고친 글", all[2])
        try cell(all[2], in: all[0]).close.press()
        wait { self.window(all[2]).attachedSheet != nil }
        let asked = window(all[2])
        try #require(asked.attachedSheet?.contentView?.descendants(NSButton.self).first { ["취소", "Cancel"].contains($0.title) }).press()
        wait { asked.attachedSheet == nil }
        Tabs.select(window(all[0]))
        // 여섯이 남았다. (832 − 140 − 20) ÷ 5 = 134
        #expect(try width() == 134 && !all[2].windowControllers.isEmpty)
        all[2].updateChangeCount(.changeCleared)
        try cell(all[2], in: all[0]).close.press()
        #expect(try width() == 134)
        window(all[3]).performClose(nil)
        // 넷이면 모두 200이다.
        #expect(try width() == 200)
        window(all[0]).setContentSize(NSSize(width: 900, height: 600))
        controller(all[0]).workspace.layoutSubtreeIfNeeded()
        // 900이면 732, 넷이면 180
        #expect(try width() == 180)
        try cell(all[4], in: all[0]).close.press()
        #expect(try width() == 180)
        window(all[0]).setContentSize(NSSize(width: 1000, height: 600))
        controller(all[0]).workspace.layoutSubtreeIfNeeded()
        #expect(try width() == 200)
        // 화면을 읽어 주는 기능으로 닫으면 포인터가 줄을 떠날 때가 오지 않는다. 지키지 않는다.
        let more = try open(["가", "나", "다", "라", "마", "바", "사"])
        TabBarView.pointer = { NSPoint(x: -500, y: -500) }
        let close = try #require(try cell(more[1], in: more[0]).accessibilityCustomActions()?.first)
        #expect(close.name == "탭 닫기" && close.handler?() == true && more[1].windowControllers.isEmpty)
        bar(more[0]).layoutSubtreeIfNeeded()
        #expect(try cell(more[6], in: more[0]).frame.width == 175)
    }

    @Test("넘치면 '모든 탭' 단추가 나오고 거기에 문서가 상태와 함께 모두 있다. 빠져 있던 문서로 가면 마지막 자리에 놓이고, 다른 탭으로 가도 남는다")
    func overflowing() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라", "마", "바"], width: 640)
        func shown(_ own: NSDocument) -> [String] { bar(own).layoutSubtreeIfNeeded(); return bar(own).widths.places.map { bar(own).documents[$0.index].name } }
        #expect(shown(all[0]) == ["가", "나", "다", "라"] && bar(all[0]).subviews.contains { ($0 as? ToolButton)?.title == "모든 탭" && !$0.isHidden })
        #expect(bar(all[0]).subviews.filter { !$0.isHidden }.allSatisfy { $0.frame.maxX <= 640 - 12 })
        type("고친 글", all[4])
        controller(all[4]).refreshNow()
        let menu = bar(all[0]).moreMenu
        #expect(menu.items.map(\.title) == ["가", "나", "다", "라", "마", "바"] && menu.items.map { $0.state == .on } == [true, false, false, false, false, false])
        #expect(menu.items[4].badge?.stringValue == "저장하지 않음" && menu.items[0].badge == nil)
        let item = menu.items[5]
        _ = item.target?.perform(try #require(item.action), with: item)
        #expect(isShown(all[5]) && shown(all[5]) == ["가", "나", "다", "바"])
        try click(try cell(all[1], in: all[5]))
        #expect(isShown(all[1]) && shown(all[1]) == ["가", "나", "다", "바"])
    }

    @Test("두 번 누르면 이름을 고치고, 오른쪽 단추의 메뉴와 ⌘로 누른 폴더의 메뉴가 그 탭의 것이다")
    func menus() throws {
        defer { end() }
        let all = try open(["가", "나"])
        // 첫 누름이 그 탭으로 가고, 둘째 누름은 새로 앞에 온 윈도우로 온다.
        try click(try cell(all[1], in: all[0]))
        try click(try cell(all[1], in: all[1]), clicks: 2)
        #expect(bar(all[1]).naming?.field.stringValue == "나" && bar(all[0]).naming == nil)
        // 줄의 다른 곳을 누르면 끝난다.
        try click(try cell(all[0], in: all[1]))
        #expect(bar(all[1]).naming == nil && isShown(all[0]))
        let menu = try #require(bar(all[0]).menu(for: try event(.rightMouseDown, try cell(all[1], in: all[0]))))
        #expect(menu.items.filter { !$0.isSeparatorItem }.map(\.title) == ["새로운 윈도우로 탭 이동", "탭 닫기", "다른 탭 닫기", "이름 변경…", "파일 경로 복사", "Finder에서 보기"] && menu.items.allSatisfy { $0.isEnabled || $0.isSeparatorItem })
        // 하나뿐이면 뗄 것도 남길 것도 없다.
        let alone = try open(["혼자"])
        let one = try #require(bar(alone[0]).menu(for: try event(.rightMouseDown, try cell(alone[0], in: alone[0]))))
        #expect(one.items.filter { !$0.isEnabled && !$0.isSeparatorItem }.map(\.title) == ["새로운 윈도우로 탭 이동", "다른 탭 닫기"])
        let rename = try #require(menu.items.first { $0.title == "이름 변경…" })
        _ = rename.target?.perform(try #require(rename.action), with: rename)
        #expect(isShown(all[1]) && bar(all[1]).naming != nil)
        bar(all[1]).naming?.end()
        var popped: NSMenu?
        DocumentWindowController.popUp = { menu, _, _ in popped = menu }
        try click(try cell(all[1], in: all[1]), flags: .command)
        let file = try #require(all[1].fileURL)
        #expect(popped?.items.first?.title.hasPrefix("나") == true && popped?.items.dropFirst().first?.title == FileManager.default.displayName(atPath: file.deletingLastPathComponent().path))
        #expect(bar(all[1]).menu(for: try event(.rightMouseDown, bar(all[1]), at: CGPoint(x: 1000, y: 20))) == nil, "빈 곳에는 탭의 메뉴가 없다")
    }

    @Test("탭의 도움말과 그림이 배포용과 읽기 전용을 말한다")
    func bound() throws {
        defer { end() }
        let own = try HancomDocument(contentsOf: fixture("distributed.hwp"), ofType: DocumentController.type)
        own.recovery = nil
        own.makeWindowControllers()
        documents.append(own)
        settle([own])
        let shown = try #require(bar(own).documents.first)
        #expect(shown.isLocked && shown.bound == "배포용 문서(읽기 전용)" && shown.detail.contains("배포용 문서(읽기 전용)"))
        #expect(try cell(own, in: own).accessibilityLabel()?.contains("배포용 문서(읽기 전용)") == true)
        controller(own).setOptions(controller(own).options)
    }

    @Test("영역을 도는 글쇠가 탭 줄에도 가고, 좌우 화살표로 옮기고 스페이스로 고르고 ⎋로 돌아간다. 화면을 읽어 주는 기능에는 탭 묶음이다")
    func keys() throws {
        defer { end() }
        let all = try open(["가", "나", "다"])
        let (own, view) = (window(all[0]), controller(all[0]).workspace)
        func press(_ characters: String, _ code: UInt16) throws { own.firstResponder?.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: own.windowNumber, context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code))) }
        let (left, right) = (String(UnicodeScalar(NSLeftArrowFunctionKey)!), String(UnicodeScalar(NSRightArrowFunctionKey)!))
        own.makeFirstResponder(view.main)
        controller(all[0]).perform("view.focus.previous")
        #expect(try own.firstResponder === bar(all[0]) && bar(all[0]).focusRingMaskBounds == cell(all[0], in: all[0]).frame)
        try press(right, 0x7C)
        try press(right, 0x7C)
        try press(left, 0x7B)
        #expect(try bar(all[0]).focusRingMaskBounds == cell(all[1], in: all[0]).frame && isShown(all[0]))
        try press(" ", 0x31)
        #expect(isShown(all[1]) && window(all[1]).firstResponder === controller(all[1]).pageView)
        Tabs.select(window(all[0]))
        bar(all[0]).takeFocus()
        try press(right, 0x7C)
        try press("\r", 0x24)
        #expect(isShown(all[1]))
        Tabs.select(window(all[0]))
        bar(all[0]).takeFocus()
        try press("\u{1b}", 0x35)
        #expect(own.firstResponder === view.main)
        #expect(try bar(all[0]).accessibilityRole() == .tabGroup && cell(all[1], in: all[0]).accessibilitySubrole() == .tabButtonSubrole)
        #expect(try cell(all[1], in: all[0]).accessibilityPerformPress() && isShown(all[1]))
    }

    @Test("빈 곳을 두 번 누르면 시스템 설정에서 정한 일을 한다")
    func doubleClick() throws {
        defer { end() }
        final class Spy: NSWindow {
            var done: [String] = []
            override func performMiniaturize(_ sender: Any?) { done.append("줄이기") }
            override func performZoom(_ sender: Any?) { done.append("확대") }
        }
        let own = Spy()
        for (action, wanted) in [(nil, ["확대"]), ("Maximize", ["확대"]), ("Minimize", ["줄이기"]), ("None", [])] as [(String?, [String])] {
            own.done = []
            TitleBar.action = { action }
            TitleBar.doubleClick(own)
            #expect(own.done == wanted)
        }
    }

    /// 성진이 보고 정하는 판. `DOOCOM_SCREENS`가 있을 때만 남는다.
    @Test("문서가 하나든 서른이든, 밝음과 어둠, 쓰지 않는 윈도우, 대비 증가에서 탭의 글과 단추가 잘리거나 겹치지 않는다")
    func boards() throws {
        defer { end() }
        let real = ["[261228 11시보도] 에이전틱 AI 개인정보 처리 안내서 발간(인공지능프라이버시팀)", "2027년 업무 추진 계획", "출장 보고서(부산)", "예산 집행 내역", "회의록"]
        let (edges, contrast, active) = (Activity.marksEdges, Palette.increasesContrast, Activity.isActive)
        defer { (Activity.marksEdges, Palette.increasesContrast, Activity.isActive) = (edges, contrast, active); Screen.keepsActivity = false }
        for (count, width) in [(1, 1240), (2, 1240), (5, 1240), (5, 640), (30, 1240)] as [(Int, CGFloat)] {
            let all = try open((0..<count).map { $0 < 5 ? real[$0] : "문서 \($0 + 1)" }, width: width)
            if count > 1 {
                type("고친 글", all[1])
                controller(all[1]).refreshNow()
                Tabs.select(window(all[1]))
            }
            let shown = all[min(1, count - 1)]
            if count == 5 {
                // 상태마다 하나씩
                var now = bar(shown).documents
                for (index, mark) in ([.working, .unsaved, .toCheck(3), .news, nil] as [OpenDocument.Mark?]).enumerated() { now[index].mark = mark }
                bar(shown).show(now, current: id(shown))
            }
            for (look, name) in Screen.appearances {
                for state in ["쓰는 중", "쓰지 않음", "대비 증가"] where state == "쓰는 중" || count == 5 && width == 1240 {
                    Screen.keepsActivity = true
                    Activity.isActive = { _ in state != "쓰지 않음" }
                    (Activity.marksEdges, Palette.increasesContrast) = ({ state == "대비 증가" }, { state == "대비 증가" })
                    window(shown).appearance = NSAppearance(named: name)
                    window(shown).contentView?.layoutSubtreeIfNeeded()
                    for own in [bar(shown)] + bar(shown).descendants(NSView.self) { own.layoutSubtreeIfNeeded(); own.needsDisplay = true }
                    let holder = controller(shown).workspace
                    #expect(Screen.faults(in: bar(shown)).isEmpty, "\(count) \(width) \(look) \(state): \(Screen.faults(in: bar(shown)))")
                    try Screen.shoot(holder, "탭-\(look)-\(count)-\(Int(width))-\(state)")
                }
            }
            for own in all { own.updateChangeCount(.changeCleared); own.close() }
            documents = []
        }
    }

    // MARK: 끌기

    /// 이 문서의 탭을 누르고, 화면의 자리들을 지나 놓는다. `isEscaping`이면 놓기 전에 ⎋를 누른다.
    private func drag(_ own: NSDocument, in shown: NSDocument, by steps: [CGPoint], isEscaping: Bool = false) throws {
        let cell = try cell(own, in: shown)
        let begins = window(shown).convertPoint(toScreen: cell.convert(CGPoint(x: 60, y: 14), to: nil))
        var at = begins
        var left = try steps.map { step in (NSPoint(x: begins.x + step.x, y: begins.y - step.y), try event(.leftMouseDragged, cell)) }
        let up = try event(.leftMouseUp, cell)
        let escape = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 0x35))
        var ends = isEscaping ? [escape, up] : [up]
        TabBarView.pointer = { at }
        TabBarView.next = {
            if !left.isEmpty { let own = left.removeFirst(); at = own.0; return own.1 }
            return ends.isEmpty ? nil : ends.removeFirst()
        }
        defer { TabBarView.next = { nil } }
        try click(cell, at: CGPoint(x: 60, y: 14))
        #expect(left.isEmpty && ends.isEmpty, "놓을 때까지 따라간다")
    }

    @Test("줄 안에서 끌면 탭이 따라오고 이웃이 비켜서며, 놓으면 그 차례가 된다. 뒤의 탭이어도 같은 누름으로 이어진다")
    func sliding() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라"])
        // 200에 4씩 떨어져 있다. 오른쪽 끝(200)이 이웃의 가운데(304)를 넘으면 바뀐다.
        try drag(all[0], in: all[0], by: [CGPoint(x: 90, y: 0)])
        #expect(names(all[0]) == ["가", "나", "다", "라"])
        try drag(all[0], in: all[0], by: [CGPoint(x: 50, y: 2), CGPoint(x: 320, y: 5)])
        #expect(names(all[0]) == ["나", "다", "가", "라"] && isShown(all[0]))
        #expect(Tabs.all(with: window(all[0])) == [all[1], all[2], all[0], all[3]].map { window($0) })
        // 뒤의 탭을 맨 앞으로. 집의 앞으로는 가지 못한다.
        settle(all)
        try drag(all[3], in: all[0], by: [CGPoint(x: -300, y: 0), CGPoint(x: -720, y: 0)])
        #expect(isShown(all[3]) && names(all[3]) == ["라", "나", "다", "가"])
        settle(all)
        #expect(try cell(all[3], in: all[3]).frame.minX == 124 && cell(all[0], in: all[3]).frame.minX == 124 + 3 * 204)
        // 갔다가 되돌아오면 그대로다.
        try drag(all[1], in: all[3], by: [CGPoint(x: 500, y: 0), CGPoint(x: 10, y: 0)])
        #expect(names(all[1]) == ["라", "나", "다", "가"])
        // ⎋는 그만두는 것이다.
        settle(all)
        try drag(all[1], in: all[1], by: [CGPoint(x: 500, y: 0)], isEscaping: true)
        #expect(try names(all[1]) == ["라", "나", "다", "가"] && cell(all[1], in: all[1]).frame.minX == 328)
        // 조금 떨린 것은 누른 것이다.
        try drag(all[2], in: all[1], by: [CGPoint(x: 2, y: 1)])
        #expect(isShown(all[2]) && names(all[2]) == ["라", "나", "다", "가"])
    }

    @Test("넘친 줄의 마지막 자리에 온 탭을 끌어도 묶음에서 맞는 자리로 간다")
    func slidingGuest() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라", "마", "바"], width: 640)
        Tabs.select(window(all[5]))
        settle(all)
        #expect(bar(all[5]).widths.places.map(\.index) == [0, 1, 2, 5])
        // 96에 4씩 셋 뒤의 300에 있다. 120까지 오면 둘째(100~196)의 가운데를 넘었다.
        try drag(all[5], in: all[5], by: [CGPoint(x: -180, y: 0)])
        #expect(names(all[5]) == ["가", "바", "나", "다", "라", "마"], "\(names(all[5]))")
        // 다른 탭을 손님의 뒤로 보내면 묶음에서도 그 뒤다.
        let more = try open(["가", "나", "다", "라", "마", "바"], width: 640)
        Tabs.select(window(more[5]))
        settle(more)
        try drag(more[0], in: more[5], by: [CGPoint(x: 470, y: 0)])
        #expect(names(more[0]) == ["나", "다", "라", "마", "바", "가"], "\(names(more[0]))")
    }

    @Test("끄는 도중 옆 문서가 닫히거나 새 문서가 끼면 끌기를 그만두고 차례를 지킨다")
    func slidingWhileChanging() throws {
        defer { end() }
        for (name, change) in [("닫힘", { (all: [HancomDocument]) in all[3].close() }), ("끼어듦", { all in _ = try? self.open(["새 글"]).first.map { Tabs.insert(self.window($0), at: 0, with: self.window(all[0])) } })] as [(String, ([HancomDocument]) -> Void)] {
            let all = try open(["가", "나", "다", "라"])
            let next = TabBarView.next
            let cell = try cell(all[0], in: all[0])
            let begins = window(all[0]).convertPoint(toScreen: cell.convert(CGPoint(x: 60, y: 14), to: nil))
            var at = begins
            var moves: [CGFloat] = [250, 480, 700]
            let (moved, up) = (try event(.leftMouseDragged, cell), try event(.leftMouseUp, cell))
            TabBarView.pointer = { at }
            TabBarView.next = {
                if moves.count == 2 { change(all); self.settle(all) }
                guard !moves.isEmpty else { return up }
                at = NSPoint(x: begins.x + moves.removeFirst(), y: begins.y)
                return moved
            }
            try click(cell, at: CGPoint(x: 60, y: 14))
            TabBarView.next = next
            settle(all)
            #expect(moves.isEmpty && names(all[0]) == (name == "닫힘" ? ["가", "나", "다"] : ["새 글", "가", "나", "다", "라"]), "\(name): \(names(all[0]))")
            #expect(try self.cell(all[0], in: all[0]).frame.minX == (name == "닫힘" ? 124 : 328), "\(name)")
        }
    }

    @Test("닫은 뒤 지키던 폭은 끌기 시작하면 풀리고, ⎋로 그만두면 끌려고 누르기 전에 보던 문서로 돌아온다")
    func slidingFromHeld() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라", "마", "바", "사"])
        let inside = window(all[0]).convertPoint(toScreen: bar(all[0]).convert(CGPoint(x: 400, y: 20), to: nil))
        TabBarView.pointer = { inside }
        try cell(all[6], in: all[0]).close.press()
        settle(all)
        #expect(try cell(all[5], in: all[0]).frame.width == 149)
        var width: CGFloat = 0
        let probe = TabBarView.canMove
        defer { TabBarView.canMove = probe }
        TabBarView.canMove = { view in
            if let own = view as? TabBarView, own.widths.places.count == 6 { width = max(width, own.widths.places[5].width) }
            return false
        }
        try drag(all[2], in: all[0], by: [CGPoint(x: 400, y: 0)], isEscaping: true)
        settle(all)
        #expect(width == 175 && isShown(all[0]) && names(all[0]) == ["가", "나", "다", "라", "마", "바"])
    }

    @Test("넘친 줄의 빈 곳에 놓은 것과 새로 넣은 탭은 맨 뒤로 가고, 고르면 보인다")
    func overflowEnd() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라", "마", "바"], width: 640)
        let own = window(all[0])
        #expect(bar(all[0]).place(atScreen: own.convertPoint(toScreen: bar(all[0]).convert(CGPoint(x: 630, y: 20), to: nil))) == 6)
        let new = try open(["새 글"], width: 640)
        Tabs.insert(window(new[0]), at: 6, with: own)
        Tabs.select(window(new[0]))
        settle(all + new)
        #expect(try names(new[0]).last == "새 글" && !cell(new[0], in: new[0]).isHidden)
    }

    @Test("저장할지 묻는 시트가 떠 있는 문서는 끌리지 않고, 끄는 것은 내용과 기록을 바꾸지 않는다")
    func keeping() throws {
        defer { end() }
        let all = try open(["가", "나", "다"])
        type("고친 글", all[0])
        settle(all)
        let recorded = controller(all[0]).session.recorded
        try drag(all[0], in: all[0], by: [CGPoint(x: 300, y: 0)])
        #expect(names(all[0]) == ["나", "가", "다"] && controller(all[0]).session.recorded == recorded && all[0].isDocumentEdited && controller(all[0]).session.state?.canUndo == true)
        settle(all)
        let sheet = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 200, height: 100), styleMask: [.titled], backing: .buffered, defer: true)
        window(all[0]).beginSheet(sheet)
        wait { self.window(all[0]).attachedSheet != nil }
        #expect(window(all[0]).attachedSheet === sheet)
        bar(all[0]).mouseDown(with: try event(.leftMouseDown, try cell(all[0], in: all[0])))
        #expect(names(all[0]) == ["나", "가", "다"])
        window(all[0]).endSheet(sheet)
        #expect(!TabDrag.drop(into: window(all[0]), at: 0))
    }

    /// 제목 막대의 자리에서는 누른 것을 앱이 받아도 macOS가 윈도우를 함께 옮긴다. 컨트롤의 자리만 빠진다. 시험으로는 포인터를 흉내 낼 수 없어, 그 조건을 본다.
    @Test("탭과 집은 컨트롤이라 끌어도 윈도우가 함께 움직이지 않는다. 누름은 그래도 줄이 받는다")
    func still() throws {
        defer { end() }
        let all = try open(["가", "나"])
        let parts = bar(all[0]).subviews
        #expect(parts.count == 5 && parts.allSatisfy { $0 is NSControl })
        let frame = try #require(window(all[0]).contentView?.superview)
        for own in parts where own is TabPlate { #expect(frame.hitTest(frame.convert(CGPoint(x: 15, y: 14), from: own)) === bar(all[0])) }
    }

    // MARK: 이름과 상태

    @Test("이름이 같으면 확장자나 폴더로 가리고, 하나를 떼면 저마다의 줄이 된다")
    func twins() throws {
        defer { end() }
        let folder = try temporaryFolder()
        var all: [HancomDocument] = []
        for name in ["보고서.hwpx", "보고서.hwp", "작년/계획.hwpx", "올해/계획.hwpx", "회의록.hwpx"] {
            let url = folder.appending(path: name)
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
            let own = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
            own.recovery = nil
            own.makeWindowControllers()
            documents.append(own)
            if let last = all.last { Tabs.insert(window(own), after: window(last)) }
            all.append(own)
        }
        settle(all)
        func told(_ own: NSDocument) -> [String] { bar(own).documents.map { $0.name + ($0.hint.map { " (\($0))" } ?? "") } }
        #expect(told(all[0]) == ["보고서 (hwpx)", "보고서 (hwp)", "계획 (작년)", "계획 (올해)", "회의록"])
        Tabs.insert(window(all[4]), at: 0, with: window(all[0]))
        #expect(told(all[0]) == ["회의록", "보고서 (hwpx)", "보고서 (hwp)", "계획 (작년)", "계획 (올해)"] && bar(all[0]).current == id(all[0]))
        Tabs.detach(window(all[2]))
        settle(all)
        #expect(told(all[2]) == ["계획"] && told(all[0]) == ["회의록", "보고서 (hwpx)", "보고서 (hwp)", "계획"])
    }

    @Test("탭에 마우스를 올리면 파일의 자리와 마지막으로 저장한 때가 나오고, 그 뒤로 고쳤으면 그렇다고 말한다")
    func detail() throws {
        defer { end() }
        let all = try open(["가", "나"])
        let at = try #require(Calendar(identifier: .gregorian).date(from: DateComponents(year: 2026, month: 12, day: 29, hour: 14, minute: 20)))
        let path = try #require(all[1].fileURL).path
        try FileManager.default.setAttributes([.modificationDate: at], ofItemAtPath: path)
        try all[1].revert(toContentsOf: URL(filePath: path), ofType: DocumentController.type)
        controller(all[1]).refreshNow()
        func tip() throws -> [String] { try #require(try cell(all[1], in: all[0]).toolTip).components(separatedBy: "\n") }
        #expect(try tip() == [(path as NSString).abbreviatingWithTildeInPath, "2026년 12월 29일 오후 2:20에 저장"])
        type("고침", all[1])
        controller(all[1]).refreshNow()
        #expect(try tip() == [(path as NSString).abbreviatingWithTildeInPath, "2026년 12월 29일 오후 2:20에 저장 · 고친 내용 있음"])
        #expect(OpenDocument(id: ObjectIdentifier(self), name: "빈 문서", mark: .toCheck(3)).detail == "아직 저장한 적이 없는 문서\n확인할 곳 3개")
    }

    @Test("macOS의 탭 막대는 사이드바를 끄거나 접혀도 늘 감추고, 그래도 종이의 읽던 줄은 남는다. +는 새 문서와 템플릿과 열기다")
    func systemBar() throws {
        defer { end() }
        let all = try open(["가", "나"])
        let own = controller(all[0])
        func bars() -> [Bool] { all.flatMap { controller($0).refreshNow(); return window($0).titlebarAccessoryViewControllers.map { !$0.isHidden } } }
        #expect(bars().allSatisfy { !$0 })
        let page = own.pageView.pagePoint(own.pageView.visibleRect.origin)
        for isOn in [false, true] {
            own.change { $0.sidebar = isOn }
            own.workspace.layoutSubtreeIfNeeded()
            #expect(bars().allSatisfy { !$0 })
        }
        let now = own.pageView.pagePoint(own.pageView.visibleRect.origin)
        #expect(now.page == page.page && abs(now.point.y - page.point.y) < 2)
        var opened: [String] = []
        DocumentWindowController.popUp = { menu, _, _ in opened = menu.items.map(\.title) }
        bar(all[0]).onAdd(bar(all[0]))
        #expect(opened == ["새 문서", "템플릿에서 새로 만들기…", "열기…"])
    }

    /// 큰 문서로 바꾸는 데 걸리는 시간: `DOOCOM_LARGE=문서의 경로`를 주고 돌린다. 화면에 내보내는 시간은 들지 않는다.
    @Test("큰 문서로 바꾸면 첫 화면을 그릴 때까지 0.1초 안이다", .enabled(if: ProcessInfo.processInfo.environment["DOOCOM_LARGE"] != nil))
    func switching() throws {
        defer { end() }
        let small = try open(["가"])[0]
        let large = try HancomDocument(contentsOf: URL(filePath: ProcessInfo.processInfo.environment["DOOCOM_LARGE"]!), ofType: DocumentController.type)
        large.recovery = nil
        large.makeWindowControllers()
        documents.append(large)
        Tabs.insert(window(large), after: window(small))
        for own in documents { window(own).setContentSize(NSSize(width: 1240, height: 820)) }
        let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 2480, pixelsHigh: 1640, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        image.size = CGSize(width: 1240, height: 820)
        var times: [Double] = []
        for _ in 0..<20 {
            Tabs.select(window(small))
            controller(small).refreshNow()
            let start = ProcessInfo.processInfo.systemUptime
            Tabs.select(window(large))
            controller(large).refreshNow()
            let view = controller(large).workspace
            view.layoutSubtreeIfNeeded()
            view.cacheDisplay(in: view.bounds, to: image)
            times.append(ProcessInfo.processInfo.systemUptime - start)
        }
        print("바꾸기(\(controller(large).session.pageCount)쪽): \(times.sorted().map { String(format: "%.0f", $0 * 1000) }.joined(separator: " "))ms")
        #expect(times.sorted()[18] < 0.1)
    }

    // MARK: 검토에서 나온 것

    @Test("이름을 고치다 ⌘W로 닫거나 다른 탭으로 가면 친 이름으로 바뀐다. 줄의 빈 곳을 누르면 끝나기만 하고 다른 문서로 가지 않는다")
    func leavingName() throws {
        defer { end() }
        let all = try open(["가", "나", "다"])
        window(all[0]).editTitle()
        bar(all[0]).naming?.field.stringValue = "새 이름"
        Tabs.step(from: window(all[0]), by: 1)
        #expect(all[0].fileURL?.lastPathComponent == "새 이름.hwpx" && bar(all[0]).naming == nil && isShown(all[1]))
        window(all[1]).editTitle()
        bar(all[1]).naming?.field.stringValue = "닫은 이름"
        let folder = try #require(all[1].fileURL).deletingLastPathComponent()
        window(all[1]).performClose(nil)
        #expect(all[1].windowControllers.isEmpty && FileManager.default.fileExists(atPath: folder.appending(path: "닫은 이름.hwpx").path))
        // 폭 640에서 긴 이름을 고치면 이웃이 비켜나 오른쪽이 빈다. 끝나면 거기에 탭이 돌아온다.
        let long = String(repeating: "아주 긴 이름 ", count: 7)
        let narrow = try open([long, "나", "다", "라", "마"], width: 640)
        window(narrow[0]).editTitle()
        #expect(bar(narrow[0]).widths.places.count == 1)
        try click(bar(narrow[0]), at: CGPoint(x: 555, y: 20))
        bar(narrow[0]).layoutSubtreeIfNeeded()
        #expect(bar(narrow[0]).naming == nil && isShown(narrow[0]) && bar(narrow[0]).widths.places.count == 4)
    }

    @Test("이름의 빗금은 Finder처럼 보이고, 폴더의 이름까지 같으면 갈릴 때까지 위의 폴더를 붙인다")
    func tellingApart() throws {
        defer { end() }
        func own(_ path: String) -> OpenDocument { OpenDocument(id: ObjectIdentifier(NSObject()), name: FileRename.shown((path as NSString).lastPathComponent).replacing(".hwpx", with: ""), file: URL(filePath: path)) }
        let keep = [own("/가/2026/보고서.hwpx"), own("/나/2026/보고서.hwpx"), own("/나/2027/보고서.hwpx"), own("/회의 12:30.hwpx")]
        // 지운 것의 번호를 다시 쓰지 않게 서로 다른 것으로 만든다.
        let marks = keep.map { _ in NSObject() }
        let all = zip(keep, marks).map { OpenDocument(id: ObjectIdentifier($1), name: $0.name, file: $0.file) }
        #expect(OpenDocument.told(apart: all).map(\.hint) == ["가/2026", "나/2026", "2027", nil] && all[3].name == "회의 12/30")
        withExtendedLifetime(marks) {}
        let slash = try open(["가:나"])
        #expect(names(slash[0]) == ["가/나"])
    }

    @Test("전체 화면의 묶음에서 떼면 보통 윈도우의 모습으로 돌아온다")
    func leavingFullScreen() throws {
        defer { end() }
        let all = try open(["가", "나", "다"])
        NotificationCenter.default.post(name: NSWindow.willEnterFullScreenNotification, object: window(all[0]))
        NotificationCenter.default.post(name: NSWindow.didEnterFullScreenNotification, object: window(all[0]))
        #expect(all.allSatisfy { bar($0).hidesLights && window($0).toolbar?.isVisible == false }, "뒤의 탭도 미리 맞춘다")
        Tabs.detach(window(all[2]))
        defer { window(all[2]).orderOut(nil) }
        #expect(!bar(all[2]).hidesLights && window(all[2]).toolbar?.isVisible == true && bar(all[0]).hidesLights)
        NotificationCenter.default.post(name: NSWindow.willExitFullScreenNotification, object: window(all[0]))
        #expect(all.allSatisfy { !bar($0).hidesLights && window($0).toolbar?.isVisible == true })
    }

    @Test("윈도우를 좁혀 초점이 있던 탭이 줄에서 빠지면 지금 탭으로 옮겨 오고 ⎋는 늘 듣는다. 화면을 읽어 주는 기능은 탭의 목록과 고른 탭을 안다")
    func focusAndReading() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라", "마", "바"], width: 1240)
        let (own, shown) = (window(all[0]), bar(all[0]))
        shown.takeFocus()
        let right = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: String(UnicodeScalar(NSRightArrowFunctionKey)!), charactersIgnoringModifiers: String(UnicodeScalar(NSRightArrowFunctionKey)!), isARepeat: false, keyCode: 0x7C))
        for _ in 0..<5 { shown.keyDown(with: right) }
        #expect(try shown.focusRingMaskBounds == cell(all[5], in: all[0]).frame)
        own.setContentSize(NSSize(width: 640, height: 600))
        controller(all[0]).workspace.layoutSubtreeIfNeeded()
        shown.layoutSubtreeIfNeeded()
        #expect(try shown.focusRingMaskBounds == cell(all[0], in: all[0]).frame && own.firstResponder === shown)
        let tabs = try #require(shown.accessibilityTabs())
        #expect(try tabs.count == 5 && tabs.first is HomeTab && (shown.accessibilityValue() as? NSView) === cell(all[0], in: all[0]))
    }

    @Test("누르고 있는 동안 눌린 모습이고, 떼면 돌아온다")
    func pressing() throws {
        defer { end() }
        let all = try open(["가", "나"])
        let chosen = try cell(all[0], in: all[0])
        let home = try #require(bar(all[0]).subviews.first { $0 is HomeTab } as? HomeTab)
        for (own, view) in [(chosen as TabPlate, chosen as NSView), (home, home)] {
            var seen = false
            TabBarView.next = { seen = own.isPressed; return nil }
            try click(view)
            #expect(seen && !own.isPressed)
        }
        #expect(chosen.close is ShowsAccent)
    }
}
