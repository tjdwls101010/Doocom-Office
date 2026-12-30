import AppKit
import Testing

@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 지금 문서를 지난 때와 비교하는 화면
@MainActor
struct ComparingTests {
    private func open(_ size: CGSize = CGSize(width: 1240, height: 800)) throws -> (bench: Bench, pane: ComparePane) {
        let bench = Bench(try Report.make())
        bench.session.startHere()
        bench.resize(size)
        bench.settle()
        return (bench, bench.window.workspace.sidebar.compare)
    }

    private func write(_ text: String, at: String, _ bench: Bench) throws {
        try bench.pick(.caret(at))
        bench.page.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
        bench.window.refreshNow()
    }

    /// 여러 줄로 접힌 글이 줄의 높이에 잘리지 않는다.
    private func expectWhole(_ pane: ComparePane) {
        let all = pane.table.descendants(DiffLines.self).filter { !$0.isHiddenOrHasHiddenAncestor }
        #expect(!all.isEmpty)
        for own in all {
            let box = own.convert(own.bounds, to: pane.table)
            #expect(own.bounds.height >= own.height(in: own.bounds.width) - 0.5 && box.maxY <= pane.table.rect(ofRow: pane.table.row(for: own)).maxY + 0.5, "\(own.lines.map(\.text)): \(own.bounds.height)")
        }
    }

    /// 고친 뒤 목록이 이만큼이 되는가. 세는 데 오래 걸리는 기계에서는 앱이 손이 쉬기를 기다렸다 센다.
    private func counts(_ wanted: Int, _ pane: ComparePane) -> Bool {
        for _ in 0..<300 where pane.spots.count != wanted { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) }
        return pane.spots.count == wanted
    }

    private func escape(_ bench: Bench) { bench.page.doCommand(by: #selector(NSResponder.cancelOperation(_:))) }
    private func texts(_ bench: Bench) -> [String] { bench.session.paragraphs.map(\.text) }

    @Test("바뀐 곳을 목록과 띠와 종이 위에 보이고, 문서와 기록은 그대로다. ⎋로 끝낸다")
    func showing() throws {
        let (bench, pane) = try open()
        let bar = bench.window.workspace.compareBar
        try write("새로 쓴 말 ", at: "s1/p3@0", bench)
        try bench.session.run([EngineOperation("para.delete", ["from": "s1/p6", "to": "s1/p6"])])
        bench.page.refresh(contentChanged: true)
        let (before, steps) = (texts(bench), bench.session.history.steps)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.settle()
        #expect(bar.isOn && !bar.isHidden && bar.told == "문서를 연 시점과 비교 · 바뀐 곳 2")
        #expect(pane.spots.map(\.kind) == [.text, .removed] && !pane.isHidden && bench.window.workspace.sidebar.history.isHidden)
        #expect(texts(bench) == before && bench.session.history.steps == steps && bench.session.isModified)
        for (look, appearance) in Screen.appearances {
            bench.window.window?.appearance = NSAppearance(named: appearance)
            pane.pick(1)
            bench.settle()
            try Screen.shoot(bench.window.workspace, "비교-\(look)")
            expectWhole(pane)
            #expect(bench.page.reviewMarks.badges.map(\.id) == [pane.spots[0].id] && Set(bench.page.reviewMarks.hits.map(\.id)) == Set(pane.spots.map(\.id)), "번호는 고른 곳에만, 띠는 모든 곳에 있다")
            #expect(Screen.faults(in: bench.window.workspace).isEmpty, "\(Screen.faults(in: bench.window.workspace))")
        }
        // 고른 칸이 있으면 그것부터 놓는다.
        try bench.session.selectCells("r1c1:r2c2", of: "s1/p6/t1")
        #expect(bench.session.context?.selected.kind == .cells)
        escape(bench)
        #expect(bar.isOn && bench.session.context?.selected.kind == .caret)
        escape(bench)
        #expect(!bar.isOn && pane.isHidden && !bench.window.workspace.sidebar.history.isHidden && bench.session.comparison == nil)
        try Screen.shoot(bench.window.workspace, "비교-끝")
        #expect(bench.page.reviewMarks.badges.isEmpty && bench.page.reviewMarks.hits.isEmpty)
    }

    @Test("줄을 고르면 본문이 그리로 가고 앞의 글이 펼쳐진다. 한 변경만 되돌리면 다음 줄이 펼쳐지고 ⌘Z로 다시 산다")
    func reverting() throws {
        let (bench, pane) = try open()
        let before = texts(bench)
        for (index, text) in ["하나 ", "둘 ", "셋 "].enumerated() { try write(text, at: "s1/p\(index * 2 + 3)@0", bench) }
        let after = texts(bench)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        let window = try #require(bench.window.window)
        window.makeFirstResponder(pane.table)
        pane.table.selectRowIndexes([2], byExtendingSelection: false)
        #expect(pane.opened == pane.spots[1].id && window.firstResponder === pane.table)
        #expect(bench.session.place?.from.hasPrefix("s1/p5") == true, "\(bench.session.place?.from ?? "")")
        let row = pane.cell(2)
        #expect(row.accessibilityLabel() == "2번, 1쪽, 지금: 둘, 되돌리기 있음", "\(row.accessibilityLabel() ?? "")")
        #expect(pane.rowHeight(2) > pane.rowHeight(1))
        // Tab이 목록에서 펼친 줄의 단추로 간다.
        bench.settle()
        #expect(FocusOrder.stops(in: bench.window.workspace.sidebar).contains { ($0 as? PillButton)?.title == "이 변경만 되돌리기" })
        try #require(row.descendants(PillButton.self).first).press()
        #expect(!texts(bench).contains { $0.hasPrefix("둘 ") } && texts(bench).contains { $0.hasPrefix("셋 ") } && pane.spots.count == 2 && pane.opened == pane.spots[1].id && pane.table.selectedRow == 2)
        #expect(bench.window.workspace.compareBar.told.hasSuffix("바뀐 곳 2 / 2"))
        bench.page.undo(nil)
        #expect(texts(bench) == after && counts(3, pane))
        // 다른 곳을 고쳐도 펼친 줄은 그대로다.
        bench.window.openDifference(pane.spots[2])
        let opened = pane.opened
        try write("끼운 줄\n", at: "s1/p1@0", bench)
        #expect(counts(4, pane) && pane.opened == opened)
        // 모두 되돌리면 바뀐 곳이 없다고 말한다.
        while let first = pane.spots.first { bench.window.revertDifference(first) }
        #expect(texts(bench) == before && bench.window.workspace.compareBar.told.hasSuffix("바뀐 곳이 없습니다"))
        #expect(pane.descendants(Label.self).contains { !$0.isHiddenOrHasHiddenAncestor && $0.stringValue == "바뀐 곳이 없습니다." })
    }

    @Test("막대가 생겨 목록의 안쪽이 좁아져도 펼친 줄의 단추가 줄 안에 있다")
    func narrowing() throws {
        let (bench, pane) = try open()
        try write("새로 쓴 말이 길어 목록에서 여러 줄로 접히고 막대가 생기면 한 줄이 더 늘어난다 ", at: "s1/p3@0", bench)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        pane.pick(1)
        bench.settle()
        let scroll = try #require(pane.table.enclosingScrollView)
        for style in [NSScroller.Style.legacy, .overlay, .legacy] {
            (scroll.scrollerStyle, scroll.autohidesScrollers) = (style, false)
            scroll.tile()
            bench.settle()
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.03))
            bench.settle()
            let button = try #require(pane.table.descendants(PillButton.self).first)
            let row = pane.table.rect(ofRow: 1)
            #expect(row.contains(button.convert(button.bounds, to: pane.table)) && row.maxY - button.convert(button.bounds, to: pane.table).maxY < 12, "\(style.rawValue): \(row) \(button.convert(button.bounds, to: pane.table))")
            expectWhole(pane)
        }
    }

    @Test("띠의 단추와 메뉴로 앞뒤의 곳에 가고, 번호를 누르면 그 줄이 펼쳐진다")
    func walking() throws {
        let (bench, pane) = try open()
        for (index, text) in ["하나 ", "둘 ", "셋 "].enumerated() { try write(text, at: "s1/p\(index * 2 + 3)@0", bench) }
        bench.window.refreshNow()
        #expect(CommandTable["tools.compare.next"].unavailable(in: bench.window.stateNow) != nil)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.window.refreshNow()
        bench.window.perform("tools.compare.next")
        let first = pane.opened
        #expect(first == pane.spots[0].id)
        bench.window.perform("tools.compare.previous")
        #expect(pane.opened == pane.spots[2].id, "처음에서 앞으로 가면 끝이다")
        bench.window.setOptions(ViewOptions(sidebar: false))
        bench.settle()
        bench.window.revealDifference(pane.spots[1].id)
        #expect(pane.opened == pane.spots[1].id && bench.window.state.panels.sidebar)
        bench.window.perform("tools.compare.end")
        #expect(!bench.window.workspace.compareBar.isOn)
    }

    @Test("기록의 줄에서 비교를 켠다. 지금 있는 줄에는 비교가 없고, 저장한 자리에는 있다")
    func starting() throws {
        let (bench, _) = try open()
        try write("하나 ", at: "s1/p3@0", bench)
        _ = try bench.session.save(to: temporaryFolder().appending(path: "가.hwpx"), allowingLoss: true)
        try write("둘 ", at: "s1/p5@0", bench)
        bench.window.perform("view.history")
        let history = bench.window.workspace.sidebar.history
        history.reload()
        let table = try #require(history.table as? HistoryTable)
        // 연 때, 하나, 저장, 둘
        #expect(history.rows.count == 4 && table.menuOf(3) == nil)
        for (row, count) in [(0, 2), (1, 1), (2, 1)] {
            let item = try #require(table.menuOf(row)?.items.first)
            #expect(item.title == "이 시점과 비교")
            _ = item.target?.perform(item.action)
            #expect(bench.window.workspace.sidebar.compare.spots.count == count, "\(row)")
            bench.window.endComparing()
        }
        #expect(texts(bench).contains { $0.hasPrefix("둘 ") })
    }

    @Test("글쇠로 한 곳을 되돌려도 초점은 목록에 있어 화살표와 ⎋가 이어서 듣는다")
    func keyboard() throws {
        let (bench, pane) = try open()
        for (index, text) in ["하나 ", "둘 ", "셋 "].enumerated() { try write(text, at: "s1/p\(index * 2 + 3)@0", bench) }
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        let window = try #require(bench.window.window)
        window.makeFirstResponder(pane.table)
        pane.table.selectRowIndexes([1], byExtendingSelection: false)
        bench.settle()
        let button = try #require(pane.table.descendants(PillButton.self).first)
        #expect(window.makeFirstResponder(button))
        button.press()
        #expect(pane.spots.count == 2 && FocusOrder.holds(pane, in: window), "\(String(describing: window.firstResponder))")
        window.makeFirstResponder(pane.table)
        pane.cancelOperation(nil)
        #expect(bench.window.comparing == nil && window.firstResponder === bench.page)
    }

    @Test("⎋는 F3 블록을 먼저 끝낸다. 모든 쪽 보기에서도 메뉴로 다니고 끝낸다. 모양 창이 떠 있으면 켜지 않는다")
    func leaving() throws {
        let (bench, _) = try open()
        try write("하나 ", at: "s1/p3@0", bench)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        bench.page.isExtending = true
        escape(bench)
        #expect(bench.window.comparing != nil && !bench.page.isExtending)
        bench.window.perform("view.pages.all")
        for id: CommandID in ["tools.compare.next", "tools.compare.previous", "tools.compare.end"] { #expect(CommandTable[id].unavailable(in: bench.window.stateNow) == nil, "\(id)") }
        bench.window.perform("tools.compare.end")
        #expect(bench.window.comparing == nil)
        if bench.window.options.allPages { bench.window.perform("view.pages.all") }
        bench.window.present(DialogID.charShape)
        #expect(bench.window.trying != nil)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        #expect(bench.window.comparing == nil && !bench.window.workspace.sidebar.isComparing)
        bench.window.dialog?.close()
    }

    @Test("지난 때를 보다가 비교를 켜도 두컴 AI의 결과가 들어와 뒤의 작업을 버리지 않는다")
    func lookingBack() throws {
        let (bench, _) = try open()
        try write("하나 ", at: "s1/p3@0", bench)
        bench.page.undo(nil)
        bench.window.perform("view.history")
        #expect(bench.window.isLookingBack)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        #expect(bench.window.isLookingBack)
        bench.window.endComparing()
        #expect(!bench.window.isLookingBack)
    }

    /// 뒤에서 읽는 것이 끝나 주 액터로 돌아올 때까지
    private func wait(_ done: () -> Bool) async throws {
        let end = Date(timeIntervalSinceNow: 20)
        while !done(), Date() < end { try await Task.sleep(for: .milliseconds(10)) }
        #expect(done())
    }

    @Test("다른 파일과 비교한다. 첫 줄에 무엇이 어느 쪽의 글인지 말하고, 되돌리는 단추는 없다. 그 파일은 그대로다")
    func files() async throws {
        let (bench, pane) = try open()
        let folder = try temporaryFolder()
        let file = folder.appending(path: "보고서_회신.hwpx")
        let other = try Report.make()
        try other.run([EngineOperation("text.insert", ["at": "s1/p3@0", "text": "회신에만 있는 말 "]), EngineOperation("para.delete", ["from": "s1/p5", "to": "s1/p5"])])
        _ = try other.save(to: file, allowingLoss: true)
        let bytes = try Data(contentsOf: file)
        bench.window.compare(withFile: file)
        try await wait { bench.window.comparing != nil }
        bench.settle()
        #expect(bench.window.workspace.compareBar.told == "‘보고서_회신.hwpx’와 비교 · 바뀐 곳 \(pane.spots.count)" && pane.spots.count == 2, "\(pane.spots.map(\.kind))")
        #expect(pane.cell(0).descendants(ChangeWords.self).first?.spoken == "이전: 보고서_회신.hwpx, 지금: 지금 문서" && !pane.tableView(pane.table, shouldSelectRow: 0))
        pane.pick(1)
        #expect(pane.opened == pane.spots[0].id && pane.table.selectedRow == 1)
        let row = pane.cell(1)
        #expect(row.descendants(PillButton.self).isEmpty && row.accessibilityLabel()?.contains("이전: 회신에만 있는 말") == true, "\(row.accessibilityLabel() ?? "")")
        bench.settle()
        #expect(bench.window.workspace.compareBar.descendants(PushButton.self).allSatisfy { $0.frame.height == $0.intrinsicContentSize.height }, "단추가 띠의 위아래 끝에 닿는다")
        try Screen.shoot(bench.window.workspace, "비교-파일")
        expectWhole(pane)
        #expect(Screen.faults(in: bench.window.workspace).isEmpty, "\(Screen.faults(in: bench.window.workspace))")
        #expect(try Data(contentsOf: file) == bytes && !bench.session.isModified)
        bench.window.endComparing()
        #expect(pane.subject == nil && pane.count == 0)
    }

    @Test("파일을 읽는 사이에 다른 탭으로 갔으면 그 탭의 사이드바를 열지 않고, 돌아오면 비교를 보인다")
    func behind() async throws {
        let allows = NSWindow.allowsAutomaticWindowTabbing
        defer { NSWindow.allowsAutomaticWindowTabbing = allows }
        NSWindow.allowsAutomaticWindowTabbing = false
        let (one, other) = (Bench(try Report.make()), Bench(try Report.make()))
        let (first, second) = (try #require(one.window.window), try #require(other.window.window))
        defer { for own in [first, second] { own.close() } }
        for own in [one, other] { own.window.change { $0.sidebar = false } }
        Tabs.insert(second, after: first)
        Tabs.select(first)
        let file = try temporaryFolder().appending(path: "회신.hwpx")
        _ = try Report.make().save(to: file, allowingLoss: true)
        one.window.compare(withFile: file)
        Tabs.select(second)
        try await wait { one.window.comparing != nil }
        #expect(!one.window.options.sidebar && !other.window.options.sidebar)
        Tabs.select(first)
        try await wait { one.window.options.sidebar }
        #expect(one.window.options.sidebar && one.window.workspace.sidebar.pane == .history && one.window.workspace.compareBar.isOn)
    }

    @Test("비교할 파일이 암호 문서면 여는 때처럼 묻고, 읽지 못하면 까닭을 말한다. 읽는 동안 끝내면 켜지지 않는다")
    func lockedFiles() async throws {
        let (bench, pane) = try open()
        let folder = try temporaryFolder()
        let file = folder.appending(path: "잠김.hwpx")
        let other = try Report.make()
        try other.setPassword(["k", "7", "x"].joined())
        _ = try other.save(to: file, allowingLoss: true)
        var asked: [String] = []
        bench.window.compare(withFile: file) { title, _ in
            asked.append(title)
            return asked.count == 1 ? "틀림" : ["k", "7", "x"].joined()
        }
        try await wait { bench.window.comparing != nil }
        #expect(asked == ["암호가 걸린 문서입니다", "암호가 올바르지 않습니다"] && pane.spots.isEmpty)
        bench.window.endComparing()
        let broken = folder.appending(path: "깨짐.hwpx")
        try Data("글".utf8).write(to: broken)
        bench.window.compare(withFile: broken)
        try await wait { bench.window.workspace.status.message?.text.contains("비교할 수 없습니다") == true }
        #expect(bench.window.comparing == nil)
        bench.window.compare(withFile: file)
        bench.window.endComparing()
        try await Task.sleep(for: .milliseconds(300))
        #expect(bench.window.comparing == nil && asked.count == 2 && bench.window.workspace.status.message == nil, "\(bench.window.workspace.status.message?.text ?? "")")
        // 읽는 동안 치고 있었으면 초점은 본문에 남는다.
        let plain = folder.appending(path: "회신.hwpx")
        _ = try Report.make().save(to: plain, allowingLoss: true)
        bench.window.window?.makeFirstResponder(bench.page)
        bench.window.compare(withFile: plain)
        try await wait { bench.window.comparing != nil }
        #expect(bench.window.window?.firstResponder === bench.page && bench.window.workspace.status.message == nil)
        // 다 읽은 순간 글자를 조합하고 있으면, 조합이 끝난 뒤에 비교를 켠다.
        bench.window.endComparing()
        bench.page.setMarkedText("하", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        bench.window.compare(withFile: plain)
        try await Task.sleep(for: .milliseconds(600))
        #expect(bench.window.comparing == nil && bench.page.hasMarkedText())
        bench.page.insertText("한", replacementRange: NSRange(location: NSNotFound, length: 0))
        try await wait { bench.window.comparing != nil }
        #expect(bench.window.comparing != nil)
    }

    @Test("두컴 AI의 표시는 비교하는 동안 가려지고, 끝내면 그대로 돌아온다")
    func besideAssistant() throws {
        let (bench, pane) = try open()
        bench.page.reviewMarks.isOn = true
        try write("하나 ", at: "s1/p3@0", bench)
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        #expect(bench.page.reviewMarks.isComparing && pane.spots.count == 1)
        bench.window.endComparing()
        #expect(!bench.page.reviewMarks.isComparing && !bench.page.reviewMarks.isOn && bench.window.comparing == nil)
    }

    @Test("바뀐 곳이 500개여도 다른 쪽을 그릴 때 한 장면을 넘기지 않는다")
    func manySpots() throws {
        let session = try Report.make()
        try session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": .string((1...6600).map { "\($0)째 줄이다" }.joined(separator: "\n") + "\n")])])
        session.startHere()
        try session.run((1...500).map { EngineOperation("text.insert", ["at": .string("s1/p\($0 * 13)@0"), "text": "고침 "]) })
        let bench = Bench(session)
        bench.resize(CGSize(width: 1240, height: 800))
        let start = Date.now
        bench.window.compare(with: .step(0), named: "문서를 연 시점")
        let opening = Date.now.timeIntervalSince(start)
        #expect(bench.window.workspace.sidebar.compare.spots.count == 500)
        var all: [Double] = []
        for page in stride(from: 3, to: 60, by: 3) {
            bench.page.scroll(CGPoint(x: 0, y: bench.page.pageFrames[page].minY))
            let start = Date.now
            _ = session.comparisonMarks(onPages: page...(page + 1))
            all.append(Date.now.timeIntervalSince(start))
        }
        let slow = all.sorted()[all.count - 2]
        print("비교 켜기 \(opening), 한 화면의 표시 \(slow)")
        #expect(slow < 0.016)
    }
}
