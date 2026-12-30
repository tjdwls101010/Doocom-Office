import AppKit
import DesignSystem
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 바뀐 줄 바로 아래에 뜨는 이전 글
@MainActor
@Suite(.serialized)
final class ChangePeekTests {
    private let old = (ChangePeeker.dwell, ChangePeeker.grace)

    init() { (ChangePeeker.dwell, ChangePeeker.grace) = (0.02, 0.02) }

    private func end() { (ChangePeeker.dwell, ChangePeeker.grace) = old }

    private func run(_ session: EngineSession, _ name: String, _ params: [String: JSONValue]) throws { try session.run([EngineOperation(name, params)]) }

    /// 열 문단 가운데 다섯 곳을 고치고 처음과 견준다.
    private func compared(size: CGSize = CGSize(width: 1240, height: 860), lines: Int = 10) throws -> Bench {
        let session = try EngineSession(newDocument: "hwpx")
        try run(session, "text.insert", ["at": "s1/p1", "text": .string((1...lines).map { "\($0)째 문단의 예산은 삼억 원이다" }.joined(separator: "\n"))])
        session.startHere()
        let bench = Bench(session, view: ViewOptions(sidebar: true))
        bench.resize(size)
        for at in stride(from: 1, through: lines, by: max(2, lines / 5)) { try run(session, "text.replace", ["find": ["text": "삼억"], "replace": "오억", "from": .string("s1/p\(at)"), "to": .string("s1/p\(at)")]) }
        bench.page.refresh(contentChanged: true)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        return bench
    }

    private func turn(_ seconds: TimeInterval = 0.08) { RunLoop.current.run(until: Date(timeIntervalSinceNow: seconds)) }
    private func places(_ bench: Bench) -> [ReviewMarks.Place] { bench.page.reviewMarks.places(in: bench.page) }
    private func texts(_ bench: Bench) -> [String] { bench.session.paragraphs.map(\.text) }
    private func key(_ text: String, _ code: UInt16, _ bench: Bench, _ flags: NSEvent.ModifierFlags = []) throws {
        bench.window.window?.sendEvent(try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: bench.window.window?.windowNumber ?? 0, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code)))
    }
    private func escape(_ bench: Bench) throws { try key("\u{1b}", 0x35, bench) }

    @Test("바뀐 줄에 잠깐 머물면 그 줄을 가리지 않고 바로 아래에 뜬다. 초점과 목록의 고른 줄은 그대로다. 스치기만 하면 뜨지 않고, 떠나면 진다")
    func hovering() throws {
        defer { end() }
        let bench = try compared()
        let (peeker, all) = (bench.window.peeker, places(bench))
        bench.window.window?.makeFirstResponder(bench.page)
        let opened = bench.window.comparing?.opened
        peeker.hover(all[1])
        #expect(peeker.panel == nil)
        peeker.hover(nil)
        turn()
        #expect(peeker.panel == nil, "스치고 지나갔다")
        peeker.hover(all[1])
        turn()
        let panel = try #require(peeker.panel)
        let line = bench.page.convert(all[1].rect, to: bench.window.workspace)
        #expect(panel.frame.minY >= line.maxY && panel.frame.minY < line.maxY + 10 && !panel.frame.intersects(line))
        #expect(bench.window.window?.firstResponder === bench.page && bench.window.comparing?.opened == opened)
        #expect(panel.descendants(DiffLines.self).first?.lines.map(\.sign) == [.removed, .added] && panel.descendants(ToolButton.self).first?.title == "2 / 5")
        #expect(Screen.faults(in: panel).isEmpty, "\(Screen.faults(in: panel))")
        try Screen.shoot(bench.window.workspace, "판")
        // 다른 줄로 가면 그 줄의 것이 된다.
        peeker.hover(all[3])
        turn()
        #expect(peeker.shown?.id == all[3].id && bench.window.workspace.descendants(ChangePeek.self).count == 1)
        // 줄과 판을 다 떠나면 진다. 판으로 건너가면 남는다.
        peeker.hover(nil)
        peeker.panel?.onHover(true)
        turn()
        #expect(peeker.panel != nil)
        peeker.panel?.onHover(false)
        turn()
        #expect(peeker.panel == nil)
    }

    @Test("치거나 굴리거나 끄는 중이거나 다른 일을 시작하면 바로 진다. 친 글은 하나도 사라지지 않는다")
    func leaving() throws {
        defer { end() }
        let bench = try compared(lines: 60)
        let (peeker, window) = (bench.window.peeker, try #require(bench.window.window))
        func show() { peeker.show(places(bench)[0], .hover) }
        window.makeFirstResponder(bench.page)
        try bench.pick(.caret("s1/p2@0"))
        for (name, act) in [
            ("굴림", { bench.page.scroll(CGPoint(x: 0, y: 200)) }), ("명령", { bench.window.perform("char.bold") }), ("탭을 떠남", { bench.window.leave() }), ("비교를 끝냄", { bench.window.endComparing() }),
        ] as [(String, () -> Void)] {
            show()
            #expect(peeker.panel != nil, "\(name)")
            act()
            #expect(peeker.panel == nil, "\(name)")
            if name == "굴림" { bench.page.scroll(.zero); bench.settle() }
        }
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        show()
        bench.page.setMarkedText("가", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(!bench.window.canPeek, "조합하는 중에는 새로 뜨지 않는다")
        bench.page.finishComposing()
        bench.settle()
        #expect(peeker.panel == nil)
        bench.window.present(DialogID.charShape)
        #expect(!bench.window.canPeek)
        bench.window.dialog?.close()
    }

    @Test("⎋는 초점이 어디에 있든 판만 거둔다. 비교는 그다음 ⎋에 끝난다")
    func escaping() throws {
        defer { end() }
        let bench = try compared()
        let (peeker, window, sidebar) = (bench.window.peeker, try #require(bench.window.window), bench.window.workspace.sidebar)
        bench.window.setOptions(ViewOptions(sidebar: true, inspector: true))
        bench.settle()
        let next = try #require(bench.window.workspace.compareBar.descendants(ToolButton.self).last)
        let field = try #require(bench.window.workspace.inspector.descendants(NumberField.self).first { $0.isEnabled && !$0.isHiddenOrHasHiddenAncestor }?.descendants(NSTextField.self).first { $0.isEditable })
        for own in [bench.page, next, sidebar.compare.table, field] as [NSView] {
            window.makeFirstResponder(own)
            let before = window.firstResponder
            peeker.show(places(bench)[0], .hover)
            try escape(bench)
            #expect(peeker.panel == nil && bench.window.comparing != nil && window.firstResponder === before, "\(own)")
        }
        sidebar.select(.find)
        window.makeFirstResponder(sidebar.find.box.input)
        peeker.show(places(bench)[0], .hover)
        try escape(bench)
        #expect(peeker.panel == nil && FocusOrder.holds(sidebar.find, in: window))
    }

    @Test("명령으로 가면 초점이 판의 '다음'에 있고 Tab이 할 일에 닿는다. 거기서 친 글은 문서에 들어간다. 띠의 단추로 가면 초점은 띠에 있다")
    func walking() throws {
        defer { end() }
        let bench = try compared()
        let (peeker, window) = (bench.window.peeker, try #require(bench.window.window))
        bench.window.perform("tools.compare.next")
        let panel = try #require(peeker.panel)
        #expect(window.firstResponder === panel.next && bench.window.comparing?.opened == bench.window.changes[0].id)
        #expect((panel.next.nextKeyView as? PillButton)?.title == "이 변경만 되돌리기")
        // Return은 판의 것이다. 글자는 문서의 것이다.
        try key("\r", 0x24, bench)
        #expect(peeker.panel != nil)
        window.makeFirstResponder(peeker.panel?.next)
        let count = texts(bench).joined().count
        try key("a", 0x00, bench)
        #expect(peeker.panel == nil && window.firstResponder === bench.page && texts(bench).joined().count == count + 1)
        bench.page.undo(nil)
        bench.settle()
        let next = try #require(bench.window.workspace.compareBar.descendants(ToolButton.self).last)
        window.makeFirstResponder(next)
        next.press()
        #expect(peeker.panel != nil && window.firstResponder === next)
        next.press()
        #expect(peeker.panel != nil && window.firstResponder === next)
        // 목록에서 고르면 뜨지 않는다. 목록에 같은 글이 있다.
        bench.window.workspace.sidebar.compare.pick(1)
        #expect(peeker.panel == nil)
    }

    @Test("긴 문서에서 친 바로 뒤에 가도, 판과 커서가 같은 곳에 있다. 늦게 센 것이 들어와도 판과 초점이 남아 스페이스가 문서에 들어가지 않는다")
    func late() throws {
        defer { end() }
        // 60쪽이 넘으면 손이 쉴 때 센다.
        let bench = try compared(lines: 3000)
        let peeker = bench.window.peeker
        #expect(bench.session.pageCount > 60)
        try bench.pick(.caret("s1/p2@0"))
        bench.page.insertText("앞에 끼운 줄\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        for _ in 0..<3 { bench.window.perform("tools.compare.next") }
        let panel = try #require(peeker.panel)
        // 커서가 있는 문단이 판이 말하는 그 글이다.
        let paragraph = try #require(bench.session.place?.caret.components(separatedBy: "@").first)
        let own = try #require(bench.session.paragraphs(from: paragraph, limit: 1).first?.text)
        #expect(own.contains("오억") && panel.descendants(DiffLines.self).first?.lines.last.map { own.contains($0.body) } == true, "\(own)")
        let before = texts(bench)
        turn(0.5)
        #expect(peeker.panel === panel && bench.window.window?.firstResponder === panel.next)
        try key(" ", 0x31, bench)
        #expect(texts(bench) == before)
    }

    @Test("판에 초점이 있는 동안 두컴 AI가 다른 곳을 고쳐도 판과 초점이 남는다")
    func others() throws {
        defer { end() }
        let bench = try compared()
        let peeker = bench.window.peeker
        bench.window.perform("tools.compare.next")
        let id = try #require(peeker.shown?.id)
        try run(bench.session, "text.insert", ["at": "s1/p10@0", "text": "다른 데서 넣은 말 "])
        bench.window.assistantChangedDocument()
        bench.settle()
        #expect(peeker.shown?.id == id && peeker.panel != nil && bench.window.window?.firstResponder === peeker.panel?.next)
        let before = texts(bench)
        try key(" ", 0x31, bench)
        #expect(texts(bench) == before)
    }

    @Test("되돌리기에 있던 초점은 다시 뜬 판의 되돌리기에 있다. 보던 곳이 없어지면 그 자리의 다음 곳으로 가고, 하나도 없어도 스페이스가 문서에 들어가지 않는다")
    func vanishing() throws {
        defer { end() }
        let bench = try compared()
        let (peeker, window) = (bench.window.peeker, try #require(bench.window.window))
        bench.window.perform("tools.compare.next")
        window.makeFirstResponder(try #require(peeker.panel?.descendants(PillButton.self).first))
        try run(bench.session, "text.insert", ["at": "s1/p10@0", "text": "다른 데서 넣은 말 "])
        bench.window.assistantChangedDocument()
        #expect((window.firstResponder as? PillButton)?.title == "이 변경만 되돌리기" && peeker.panel != nil)
        let second = bench.window.changes[1].id
        try run(bench.session, "text.replace", ["find": ["text": "오억"], "replace": "삼억", "from": "s1/p1", "to": "s1/p1"])
        bench.window.assistantChangedDocument()
        #expect(peeker.shown?.id == second && window.firstResponder === peeker.panel?.next)
        try run(bench.session, "text.replace", ["find": ["text": "오억"], "replace": "삼억"])
        try run(bench.session, "text.replace", ["find": ["text": "다른 데서 넣은 말 "], "replace": ""])
        bench.window.assistantChangedDocument()
        #expect(bench.window.changes.isEmpty && peeker.panel == nil && window.firstResponder !== bench.page)
        let before = texts(bench)
        try key(" ", 0x31, bench)
        #expect(texts(bench) == before)
    }

    @Test("앞뒤로 가서 뜬 판은 마우스가 그리로 오는 동안 남고, 멀어지면 진다")
    func leavingHeld() throws {
        let mouse = ChangePeeker.mouse
        defer { ChangePeeker.mouse = mouse; end() }
        let bench = try compared()
        let (peeker, window) = (bench.window.peeker, try #require(bench.window.window))
        window.makeFirstResponder(bench.page)
        var at = window.convertPoint(toScreen: CGPoint(x: 300, y: 30))
        ChangePeeker.mouse = { at }
        peeker.go(1, .bar)
        let panel = try #require(peeker.panel)
        let goal = window.convertToScreen(panel.convert(panel.bounds, to: nil))
        for step in 1...4 {
            at = CGPoint(x: at.x + (goal.midX - at.x) * CGFloat(step) / 6, y: at.y + (goal.minY - at.y) * CGFloat(step) / 6)
            peeker.hover(nil)
            turn(0.04)
            #expect(peeker.panel === panel, "\(step)")
        }
        at.y -= 100
        peeker.hover(nil)
        turn()
        #expect(peeker.panel == nil)
    }

    @Test("확대하면 줄이 같은 자리에 있어도 진다")
    func zooming() throws {
        defer { end() }
        let bench = try compared()
        let peeker = bench.window.peeker
        bench.page.setZoom(1)
        bench.settle()
        peeker.show(places(bench)[0], .hover)
        #expect(peeker.panel != nil)
        bench.page.setZoom(0.8)
        bench.settle()
        #expect(peeker.panel == nil)
    }

    @Test("두 쪽 보기에서 쪽을 넘는 문단으로 가면 판은 커서가 있는 줄에 뜬다. 그 줄에서 바뀐 것을 보이고 그대로 읽는다")
    func crossing() throws {
        defer { end() }
        let session = try EngineSession(newDocument: "hwpx")
        let long = String(repeating: "가나다라 마바사 ", count: 60)
        try run(session, "text.insert", ["at": "s1/p1", "text": .string((1...26).map { "\($0)째 처음말 \(long)끝이전" }.joined(separator: "\n"))])
        session.startHere()
        let bench = Bench(session, view: ViewOptions(sidebar: true))
        bench.resize(CGSize(width: 1700, height: 900))
        try run(session, "text.replace", ["find": ["text": "처음말"], "replace": "첫지금"])
        try run(session, "text.replace", ["find": ["text": "끝이전"], "replace": "끝지금"])
        bench.page.refresh(contentChanged: true)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.window.perform("view.pages.two")
        bench.settle()
        var seen = 0
        for spot in bench.window.changes {
            bench.window.openChange(spot)
            bench.settle()
            let own = places(bench).filter { $0.id == spot.id }
            guard Set(own.map(\.page)).count > 1 else { continue }
            seen += 1
            let caret = bench.page.viewRect(bench.session.caret)
            let place = bench.page.reviewMarks.place(of: spot.id, in: bench.page)
            #expect(place.rect.insetBy(dx: -3, dy: -1).contains(CGPoint(x: caret.minX, y: caret.midY)), "\(place.rect) \(caret)")
            let last = try #require(own.last)
            bench.window.peeker.show(last, .hover)
            let panel = try #require(bench.window.peeker.panel)
            #expect(panel.accessibilityLabel()?.contains("끝지금") == true && panel.accessibilityLabel()?.contains("첫지금") == false, "\(panel.accessibilityLabel() ?? "")")
        }
        #expect(seen > 0)
    }

    @Test("문단이 빠진 자리의 − 에 올려도 뜬다")
    func gone() throws {
        defer { end() }
        let bench = try compared()
        try run(bench.session, "para.delete", ["from": "s1/p2", "to": "s1/p2"])
        bench.page.refresh(contentChanged: true)
        bench.window.readComparison()
        bench.settle()
        try Screen.shoot(bench.window.workspace, "판-빠진 자리")
        let spot = try #require(bench.window.changes.first { $0.kind == .removed })
        let pill = try #require(bench.page.reviewMarks.hits.last { $0.id == spot.id }).rect
        #expect(bench.page.reviewMarks.place(at: CGPoint(x: pill.midX, y: pill.midY), in: bench.page)?.id == spot.id)
    }

    @Test("뜨기 전에 굴려 그 줄이 옮겨 갔으면 뜨지 않는다")
    func scrolling() throws {
        defer { end() }
        let bench = try compared(lines: 60)
        let peeker = bench.window.peeker
        peeker.hover(places(bench)[0])
        bench.page.scroll(CGPoint(x: 0, y: 200))
        turn()
        #expect(peeker.panel == nil)
        peeker.hover(places(bench)[0])
        turn()
        #expect(peeker.panel != nil)
    }

    @Test("낮은 윈도우에서 긴 글이 바뀌어도 줄을 가리지 않고, 단추까지 본문 안에 있다")
    func short() throws {
        defer { end() }
        let session = try EngineSession(newDocument: "hwpx")
        try run(session, "text.insert", ["at": "s1/p1", "text": .string((1...20).map { "\($0)째 문단" }.joined(separator: "\n"))])
        try run(session, "text.rewrite", ["at": "s1/p6", "text": .string(String(repeating: "가나다라 마바사 ", count: 40))])
        session.startHere()
        let bench = Bench(session, view: ViewOptions(sidebar: false))
        bench.resize(CGSize(width: 640, height: 420))
        try run(session, "text.rewrite", ["at": "s1/p6", "text": .string(String(repeating: "아자차카 타파하 ", count: 40))])
        bench.page.refresh(contentChanged: true)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.window.setOptions(ViewOptions(sidebar: false))
        bench.settle()
        let (view, workspace) = (bench.page, bench.window.workspace)
        let spot = try #require(bench.window.changes.first)
        bench.window.openChange(spot)
        bench.settle()
        let stage = workspace.convert(workspace.scroll.contentView.bounds, from: workspace.scroll.contentView)
        #expect(stage.height < 260)
        for place in places(bench) where stage.contains(view.convert(place.rect, to: workspace)) {
            bench.window.peeker.show(place, .hover)
            let panel = try #require(bench.window.peeker.panel)
            #expect(stage.contains(panel.frame) && !panel.frame.intersects(view.convert(place.rect, to: workspace)), "\(panel.frame) \(view.convert(place.rect, to: workspace)) \(stage)")
            #expect(Screen.faults(in: panel).isEmpty, "\(Screen.faults(in: panel))")
        }
        try Screen.shoot(workspace, "판-낮은 윈도우")
    }

    @Test("친 뒤에는 마우스가 정말 움직일 때까지 다시 뜨지 않는다")
    func resting() throws {
        let mouse = ChangePeeker.mouse
        defer { ChangePeeker.mouse = mouse; end() }
        let bench = try compared()
        let (peeker, place) = (bench.window.peeker, places(bench)[0])
        var at = CGPoint(x: 100, y: 100)
        ChangePeeker.mouse = { at }
        bench.window.window?.makeFirstResponder(bench.page)
        for isShown in [true, false] {
            if isShown { peeker.show(place, .hover) }
            try key("a", 0x00, bench)
            #expect(peeker.panel == nil)
            peeker.hover(places(bench)[0])
            turn()
            #expect(peeker.panel == nil)
        }
        at.x += 10
        peeker.hover(places(bench)[0])
        turn()
        #expect(peeker.panel != nil)
    }

    @Test("종이에 자리가 없는 용지 설정도 판이 떠서, 스페이스로 '다음'을 이어 눌러도 문서에 빈칸이 들어가지 않는다")
    func settings() throws {
        defer { end() }
        let bench = try compared()
        try run(bench.session, "page.setup", ["at": "s1/p1", "set": ["landscape": true]])
        bench.page.refresh(contentChanged: true)
        bench.window.readComparison()
        bench.settle()
        let peeker = bench.window.peeker
        #expect(bench.window.changes.contains { $0.kind == .setting })
        let texts = texts(bench)
        bench.window.perform("tools.compare.next")
        for step in 0..<8 {
            let panel = try #require(peeker.panel)
            #expect(bench.window.window?.firstResponder === panel.next, "\(step)")
            panel.next.press()
        }
        #expect(self.texts(bench) == texts)
        // 글쇠로 다니는 동안 마우스가 다른 줄에 있어도 판과 초점은 그대로다.
        let (panel, other) = (peeker.panel, try #require(places(bench).first { $0.id != peeker.shown?.id }))
        ChangePeeker.mouse = { CGPoint(x: 9_999, y: 9_999) }
        defer { ChangePeeker.mouse = { NSEvent.mouseLocation } }
        peeker.hover(other)
        turn()
        #expect(peeker.panel === panel && bench.window.window?.firstResponder === panel?.next)
    }

    @Test("윈도우의 크기가 바뀌면 진다. 좁은 윈도우에서 겹쳐 뜬 두컴 AI의 판은 덮지 않는다")
    func resizing() throws {
        defer { end() }
        let bench = try compared()
        bench.window.setOptions(ViewOptions(sidebar: false))
        bench.settle()
        let peeker = bench.window.peeker
        peeker.show(places(bench)[0], .hover)
        #expect(peeker.panel != nil)
        bench.window.workspace.needsLayout = true
        bench.window.workspace.layoutSubtreeIfNeeded()
        #expect(peeker.panel != nil, "배치만 다시 한 것으로는 지지 않는다")
        bench.resize(CGSize(width: 1500, height: 860))
        #expect(peeker.panel == nil)
        // 종이가 윈도우보다 크면 본문의 크기는 그대로이고 보이는 자리만 줄어든다.
        bench.page.setZoom(3)
        bench.settle()
        let size = bench.page.frame.size
        peeker.show(places(bench)[0], .hover)
        #expect(peeker.panel != nil)
        bench.resize(CGSize(width: 1400, height: 700))
        #expect(bench.page.frame.size == size && peeker.panel == nil)
    }

    @Test("앞뒤는 판이 뜬 곳에서 센다. 목록의 1번을 고른 채 4번 위의 판에서 다음을 누르면 5번이다. 목록에서도 골라지고 판이 그 자리에 다시 뜬다")
    func counting() throws {
        defer { end() }
        let bench = try compared()
        let (peeker, all) = (bench.window.peeker, bench.window.changes)
        bench.window.openDifference(all[0])
        peeker.show(try #require(places(bench).first { $0.id == all[3].id }), .hover)
        try #require(peeker.panel).next.press()
        #expect(bench.window.comparing?.opened == all[4].id && peeker.shown?.id == all[4].id && peeker.panel != nil)
        // 우리가 굴리고 옮긴 뒤에 마우스가 조금 움직여도 남는다.
        peeker.hover(nil)
        turn()
        #expect(peeker.panel != nil)
        // '5 / 5'를 누르면 목록에서 보인다.
        bench.window.setOptions(ViewOptions(sidebar: false))
        bench.settle()
        peeker.show(try #require(places(bench).first { $0.id == all[1].id }), .hover)
        try #require(peeker.panel?.descendants(ToolButton.self).first).press()
        #expect(bench.window.comparing?.opened == all[1].id && bench.window.state.panels.sidebar && peeker.panel == nil)
    }

    @Test("판에서 되돌리면 목록에서 한 것과 같고 본문은 그 자리에 있다. 따로 되돌릴 수 없으면 까닭을 말하고, 다른 파일이면 단추가 없다")
    func reverting() throws {
        defer { end() }
        let bench = try compared(lines: 60)
        let peeker = bench.window.peeker
        bench.page.scroll(CGPoint(x: 0, y: 100))
        bench.settle()
        let place = try #require(places(bench).last)
        let index = try #require(bench.window.changes.firstIndex { $0.id == place.id })
        let at = bench.page.visibleRect.origin
        peeker.show(place, .hover)
        let button = try #require(peeker.panel?.descendants(PillButton.self).first)
        #expect(button.title == "이 변경만 되돌리기" && button.isEnabled)
        button.press()
        #expect(peeker.panel == nil && bench.window.changes.count == 4 && !bench.window.changes.contains { $0.id == place.id } && index < 5)
        #expect(bench.page.visibleRect.origin == at, "본문이 옮겨 갔다")
        // 그사이 없어진 곳이면 아무것도 하지 않고 거둔다.
        let count = bench.session.recorded
        let other = try #require(places(bench).first)
        peeker.show(other, .hover)
        let late = try #require(peeker.panel?.descendants(PillButton.self).first)
        bench.page.undo(nil)
        bench.window.revertDifference(try #require(bench.window.changes.first { $0.ids.contains(other.id) }))
        let now = texts(bench)
        late.press()
        #expect(texts(bench) == now && bench.session.recorded != count + 5)
    }

    @Test("아래에 자리가 없으면 위에, 칸이면 표의 밖에 뜬다. 좁은 윈도우에서도 잘리지 않는다", arguments: [1240.0, 640.0])
    func placing(_ width: CGFloat) throws {
        defer { end() }
        let session = try Report.make()
        session.startHere()
        let bench = Bench(session, view: ViewOptions(sidebar: width > 700))
        bench.resize(CGSize(width: width, height: 700))
        try run(session, "text.rewrite", ["at": .string("\(Report.table)/r3c2/p1"), "text": "올해 안에 끝낼 일"])
        try run(session, "text.rewrite", ["at": .string("\(Report.table)/r1c3/p1"), "text": "하반기"])
        try run(session, "text.replace", ["find": ["text": "고쳐서 내놓는다"], "replace": "고쳐서 모두에게 내놓는다"])
        bench.page.refresh(contentChanged: true)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        let (view, workspace) = (bench.page, bench.window.workspace)
        let stage = workspace.convert(workspace.scroll.contentView.bounds, from: workspace.scroll.contentView)
        for spot in bench.window.changes {
            bench.window.openChange(spot)
            bench.settle()
            for place in places(bench) where place.id == spot.id {
                bench.window.peeker.show(place, .hover)
                let (panel, line) = (try #require(bench.window.peeker.panel).frame, view.convert(place.rect, to: workspace))
                #expect(stage.contains(panel) && !panel.intersects(line), "\(panel) \(line) \(stage)")
                if let table = place.table.map({ view.convert($0, to: workspace) }) { #expect(!panel.intersects(table.insetBy(dx: 1, dy: 1)), "\(panel) \(table)") }
                #expect(Screen.faults(in: bench.window.peeker.panel!).isEmpty, "\(Screen.faults(in: bench.window.peeker.panel!))")
                try Screen.shoot(workspace, "판-\(Int(width))-\(spot.number)")
            }
        }
        // 화면의 맨 아래에 걸린 줄이면 위에 뜬다.
        let last = try #require(places(bench).last)
        view.scroll(CGPoint(x: 0, y: max(0, last.rect.maxY + 12 - view.visibleRect.height)))
        bench.settle()
        let place = try #require(places(bench).last)
        bench.window.peeker.show(place, .hover)
        #expect(try #require(bench.window.peeker.panel).frame.maxY <= view.convert(place.rect, to: workspace).minY)
    }

    @Test("칸의 곳은 목록에서 고르면 종이에 '1 / 2'가 있고, 모양만 바뀐 문단은 띠에 올려야 뜨고 무엇이 바뀌었는지 말한다")
    func looks() throws {
        defer { end() }
        let session = try EngineSession(newDocument: "hwpx")
        try run(session, "text.insert", ["at": "s1/p1", "text": "첫째 문단\n둘째 문단"])
        session.startHere()
        let bench = Bench(session, view: ViewOptions(sidebar: true))
        bench.resize(CGSize(width: 1240, height: 860))
        try run(session, "para.format", ["from": "s1/p2", "to": "s1/p2", "set": ["line_spacing": ["percent": 180]]])
        bench.page.refresh(contentChanged: true)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        let (view, place) = (bench.page, try #require(places(bench).first))
        #expect(view.reviewMarks.place(at: CGPoint(x: place.rect.midX, y: place.rect.midY), in: view) == nil)
        #expect(view.reviewMarks.place(at: CGPoint(x: place.rect.minX - 7, y: place.rect.midY), in: view)?.id == place.id)
        bench.window.peeker.show(place, .hover)
        #expect(bench.window.peeker.panel?.descendants(DiffLines.self).first?.lines.map(\.text) == ["줄 간격 160 → 180%"])
        bench.window.endComparing()
        // 칸의 띠는 글에 붙어 있다. 보이는 띠의 가운데에 올리면 뜬다.
        let report = Bench(try Report.make(), view: ViewOptions(sidebar: true))
        report.session.startHere()
        report.resize(CGSize(width: 1240, height: 860))
        try run(report.session, "para.format", ["from": .string("\(Report.table)/r1c2/p1"), "to": .string("\(Report.table)/r1c2/p1"), "set": ["alignment": "right"]])
        report.page.refresh(contentChanged: true)
        report.window.compare(with: .step(0), named: "문서를 연 시점")
        for zoom in [0.5, 1, 3] {
            report.page.setZoom(zoom)
            report.settle()
            let mark = try #require(report.session.comparisonMarks(onPages: 0...0).first { $0.isInCell })
            let line = report.page.viewRect(try #require(mark.lines.first))
            let band = try #require(ReviewMarks.bars([line], isInCell: true, zoom: zoom).first)
            #expect(report.page.reviewMarks.place(at: CGPoint(x: band.midX, y: band.midY), in: report.page)?.id == mark.id, "\(zoom)배")
        }
    }
}
