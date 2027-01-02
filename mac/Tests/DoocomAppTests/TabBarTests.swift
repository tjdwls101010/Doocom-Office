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
    private let old = (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing, DocumentWindowController.popUp, TitleBar.action, TabBarView.canMove)

    init() {
        _ = NSApplication.shared
        NSWindow.allowsAutomaticWindowTabbing = false
        Tabs.windows = { [unowned self] in MainActor.assumeIsolated { self.documents.compactMap { $0.windowControllers.first?.window } } }
        Tabs.candidates = { [] }
        TabBarView.canMove = { _ in false }
    }

    private func end() {
        for own in documents { own.close() }
        (Tabs.windows, Tabs.candidates, NSWindow.allowsAutomaticWindowTabbing, DocumentWindowController.popUp, TitleBar.action, TabBarView.canMove) = old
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
            window(own).setFrame(CGRect(x: 0, y: 100, width: width, height: 700), display: false)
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
        func marks(_ own: TabCell) -> Bool { own.subviews.contains { $0 is NSStackView && !$0.isHidden && !($0 as! NSStackView).arrangedSubviews.isEmpty } }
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
        // 1072에 일곱이면 (1072 − 24) ÷ 7 = 149
        let all = try open(["가", "나", "다", "라", "마", "바", "사"])
        #expect(try cell(all[1], in: all[0]).frame.width == 149)
        let at = try cell(all[1], in: all[0]).close.convert(CGPoint(x: 9, y: 9), to: bar(all[0]))
        func close(in shown: NSDocument) throws { try click(bar(shown), at: at) }
        for own in all[...1] { bar(own).mouseMoved(with: try event(.mouseMoved, bar(own), at: at)) }
        bar(all[0]).layoutSubtreeIfNeeded()
        for own in all { bar(own).cell(id(own))?.layoutSubtreeIfNeeded() }
        try cell(all[1], in: all[0]).layoutSubtreeIfNeeded()
        try close(in: all[0])
        #expect(all[1].windowControllers.isEmpty && names(all[0]) == ["가", "다", "라", "마", "바", "사"])
        bar(all[0]).layoutSubtreeIfNeeded()
        #expect(try cell(all[2], in: all[0]).frame.width == 149 && cell(all[2], in: all[0]).frame.contains(at), "다음 탭이 포인터 아래로 온다")
        // 앞의 탭을 닫는다.
        try cell(all[0], in: all[0]).close.press()
        let next = try #require(all.first { !$0.windowControllers.isEmpty && isShown($0) })
        bar(next).layoutSubtreeIfNeeded()
        #expect(try all[0].windowControllers.isEmpty && cell(next, in: next).frame.width == 149)
        bar(next).mouseExited(with: try event(.mouseMoved, bar(next)))
        bar(next).layoutSubtreeIfNeeded()
        #expect(try cell(next, in: next).frame.width == 200, "줄을 떠나면 푼다")
    }

    @Test("저장할지 묻게 되거나, 글쇠로 닫거나, 윈도우의 폭이 바뀌면 지키던 폭을 바로 푼다")
    func releasing() throws {
        defer { end() }
        let all = try open(["가", "나", "다", "라", "마", "바", "사", "아"])
        func width() throws -> CGFloat { bar(all[0]).layoutSubtreeIfNeeded(); return try cell(all[7], in: all[0]).frame.width }
        // 여덟이면 130.5라 고른 것이 140, 나머지는 (1072 − 140 − 28) ÷ 7 = 129
        #expect(try width() == 129)
        try cell(all[1], in: all[0]).close.press()
        #expect(try width() == 129)
        type("고친 글", all[2])
        try cell(all[2], in: all[0]).close.press()
        wait { self.window(all[2]).attachedSheet != nil }
        let asked = window(all[2])
        try #require(asked.attachedSheet?.contentView?.descendants(NSButton.self).first { ["취소", "Cancel"].contains($0.title) }).press()
        wait { asked.attachedSheet == nil }
        Tabs.select(window(all[0]))
        // 일곱이 남았다.
        #expect(try width() == 149 && !all[2].windowControllers.isEmpty)
        all[2].updateChangeCount(.changeCleared)
        try cell(all[2], in: all[0]).close.press()
        #expect(try width() == 149)
        window(all[3]).performClose(nil)
        // 다섯이면 모두 200이다.
        #expect(try width() == 200)
        window(all[0]).setContentSize(NSSize(width: 900, height: 700))
        controller(all[0]).workspace.layoutSubtreeIfNeeded()
        // 900이면 732, 다섯이면 143
        #expect(try width() == 143)
        try cell(all[4], in: all[0]).close.press()
        #expect(try width() == 143)
        window(all[0]).setContentSize(NSSize(width: 1000, height: 700))
        controller(all[0]).workspace.layoutSubtreeIfNeeded()
        #expect(try width() == 200)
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
        #expect(menu.items.filter { !$0.isSeparatorItem }.map(\.title) == ["새로운 윈도우로 탭 이동", "탭 닫기", "다른 탭 닫기", "이름 변경…", "파일 경로 복사", "Finder에서 보기"])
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
            for (look, name) in Screen.appearances {
                for state in ["쓰는 중", "쓰지 않음", "대비 증가"] where state == "쓰는 중" || count == 5 && width == 1240 {
                    Screen.keepsActivity = true
                    Activity.isActive = { _ in state != "쓰지 않음" }
                    (Activity.marksEdges, Palette.increasesContrast) = ({ state == "대비 증가" }, { state == "대비 증가" })
                    window(shown).appearance = NSAppearance(named: name)
                    settle([shown])
                    let holder = controller(shown).workspace
                    #expect(Screen.faults(in: bar(shown)).isEmpty, "\(count) \(width) \(look) \(state): \(Screen.faults(in: bar(shown)))")
                    try Screen.shoot(holder, "탭-\(look)-\(count)-\(Int(width))-\(state)")
                }
            }
            for own in all { own.updateChangeCount(.changeCleared); own.close() }
            documents = []
        }
    }
}
