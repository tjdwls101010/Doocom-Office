import AppKit
import Testing

@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 사이드바의 기록
@MainActor
struct HistoryTests {
    private func open(_ size: CGSize = CGSize(width: 1240, height: 800)) throws -> (bench: Bench, pane: HistoryPane) {
        let bench = Bench(try Report.make())
        bench.session.startHere()
        bench.resize(size)
        bench.window.perform("view.history")
        bench.settle()
        return (bench, bench.window.workspace.sidebar.history)
    }

    private func names(_ pane: HistoryPane) -> [String] {
        pane.reload()
        return pane.rows.map { row in
            switch row {
            case .step(let own): HistoryPane.name(own) + (own.isNow ? "*" : own.isUndone ? "-" : "")
            case .saved: "저장"
            case .dropped(let own): "버림 \(own.count)"
            }
        }
    }

    private func write(_ text: String, at: String, _ bench: Bench) throws {
        try bench.pick(.caret(at))
        bench.page.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
        bench.window.refreshNow()
    }

    @Test("한 일이 줄마다 있고 바뀐 글과 쪽을 말한다. 화살표로 옮기면 본문이 따라오고 초점은 목록에, 누르면 본문에 있다")
    func travelling() throws {
        let (bench, pane) = try open()
        #expect(names(pane) == ["문서를 연 시점*"])
        try write("새로 쓴 말", at: "s1/p3@0", bench)
        try bench.session.run([EngineOperation("para.format", ["from": "s1/p5", "to": "s1/p5", "set": ["alignment": "center"]])])
        try write("또 쓴 말", at: "s1/p5@0", bench)
        #expect(names(pane) == ["문서를 연 시점", "입력", "문단 모양", "입력*"])
        let cell = try #require(pane.cell(1).subviews.first?.accessibilityLabel())
        #expect(cell == "1번, 입력, 지금: 새로 쓴 말, 1쪽, 방금")
        let window = try #require(bench.window.window)
        window.makeFirstResponder(pane.table)
        let text = { bench.session.paragraphs.map(\.text).joined() }
        pane.table.selectRowIndexes([1], byExtendingSelection: false)
        #expect(text().contains("새로 쓴 말") && !text().contains("또 쓴 말") && window.firstResponder === pane.table)
        #expect(names(pane) == ["문서를 연 시점", "입력*", "문단 모양-", "입력-"] && pane.table.selectedRow == 1)
        pane.pick(0)
        #expect(!text().contains("새로 쓴 말") && window.firstResponder === bench.page && !bench.session.isModified)
        // ⌘Z와 ⇧⌘Z를 누르면 목록의 자리가 바로 움직인다.
        bench.page.redo(nil)
        #expect(pane.table.selectedRow == 1)
        bench.page.redo(nil)
        bench.page.redo(nil)
        #expect(pane.table.selectedRow == 3)
        bench.page.undo(nil)
        #expect(pane.table.selectedRow == 2)
    }

    @Test("돌아간 뒤 고치면 버린 것을 알리고 되살린다. 평소의 ⌘Z 뒤에 고친 것은 알리지 않지만 목록에는 있다")
    func dropping() throws {
        let (bench, pane) = try open()
        for (index, text) in ["하나", "둘", "셋"].enumerated() { try write(text, at: "s1/p\(index * 2 + 3)@0", bench) }
        let before = bench.session.paragraphs.map(\.text)
        #expect(names(pane).count == 4)
        pane.pick(1)
        bench.window.refreshNow()
        try write("새 길", at: "s1/p9@0", bench)
        turn()
        let status = bench.window.workspace.status
        #expect(status.message?.text == "이후의 작업 2개가 삭제되었습니다" && status.act?.title == "복구")
        #expect(names(pane) == ["문서를 연 시점", "입력", "입력*", "버림 2"])
        try Screen.shoot(bench.window.workspace, "기록-버린 것")
        #expect(Screen.faults(in: pane).isEmpty, "\(Screen.faults(in: pane))")
        status.act?.press()
        #expect(bench.session.paragraphs.map(\.text) == before && status.message == nil)
        #expect(names(pane) == ["문서를 연 시점", "입력", "입력", "삭제된 작업 복구*"])
        bench.page.undo(nil)
        bench.window.refreshNow()
        try write("오타", at: "s1/p9@0", bench)
        turn()
        #expect(status.message == nil && names(pane).last == "버림 1")
        // 목록에서도 되살린다. 글쇠로는 화살표로 고르고 Return을 누른다. 지나가기만 하면 아무 일도 없다.
        let row = try #require(pane.rows.lastIndex { if case .dropped = $0 { true } else { false } })
        #expect(pane.tableView(pane.table, shouldSelectRow: row))
        bench.window.window?.makeFirstResponder(pane.table)
        pane.table.selectRowIndexes([row], byExtendingSelection: false)
        #expect(bench.session.paragraphs.map(\.text) != before && pane.table.selectedRow == row)
        pane.enter(row)
        #expect(bench.session.paragraphs.map(\.text) == before)
        bench.page.undo(nil)
        try write("딴 길", at: "s1/p9@0", bench)
        pane.reload()
        // 새것이 위에 있다.
        let newest = try #require(pane.rows.firstIndex { if case .dropped = $0 { true } else { false } })
        try #require(pane.cell(newest).descendants(ToolButton.self).first).press()
        #expect(bench.session.paragraphs.map(\.text) == before)
    }

    @Test("목록을 누르면 조합 중인 글자를 버리고 그 줄로 간다. 확정하면 갈 줄이 버려진다")
    func composing() throws {
        let (bench, pane) = try open()
        try write("하나", at: "s1/p3@0", bench)
        try write("둘", at: "s1/p5@0", bench)
        pane.reload()
        bench.page.undo(nil)
        let window = try #require(bench.window.window)
        window.makeFirstResponder(bench.page)
        bench.page.setMarkedText("가", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(bench.page.hasMarkedText())
        press(pane, 2)
        window.makeFirstResponder(pane.table)
        #expect(!bench.page.hasMarkedText() && bench.session.state?.canRedo == true)
        pane.pick(2)
        #expect(bench.session.paragraphs.contains { $0.text.hasPrefix("둘") })
        // 이미 있는 줄이나 저장한 자리의 선을 누르면 갈 데가 없다. 치던 글자를 지킨다.
        _ = try bench.session.save(to: temporaryFolder().appending(path: "가.hwpx"), allowingLoss: true)
        pane.reload()
        for row in [2, 3] {
            window.makeFirstResponder(bench.page)
            bench.page.setMarkedText("녕", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
            press(pane, row)
            #expect(bench.page.hasMarkedText(), "\(row)")
            bench.page.dropComposing()
        }
    }

    /// 다음 차례에 하는 알림까지
    private func turn() { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }

    /// 마우스로 줄을 누르는 순간. 그 뒤에 본문이 초점을 잃는다.
    private func press(_ pane: HistoryPane, _ row: Int) { (pane.table as? HistoryTable)?.onPress(row) }

    @Test("숫자 칸에 치던 수는 되돌린 줄로 갈 때 버린다. 넣으면 갈 줄이 버려진다")
    func typingNumbers() throws {
        let (bench, pane) = try open()
        try write("하나", at: "s1/p3@0", bench)
        try write("둘", at: "s1/p5@0", bench)
        bench.page.undo(nil)
        pane.reload()
        bench.window.setOptions(ViewOptions(inspector: true))
        bench.settle()
        let window = try #require(bench.window.window)
        let own = try #require(bench.window.workspace.descendants(NumberField.self).first { $0.isEnabled && !$0.isHiddenOrHasHiddenAncestor && $0 !== bench.window.workspace.status.percent })
        let field = try #require(own.descendants(NSTextField.self).first { $0.isEditable })
        window.makeFirstResponder(field)
        let editor = try #require(field.currentEditor())
        editor.string = "33"
        #expect(NumberField.typing(in: window) === own)
        press(pane, 2)
        window.makeFirstResponder(pane.table)
        #expect(bench.session.state?.canRedo == true)
        pane.pick(2)
        #expect(bench.session.paragraphs.contains { $0.text.hasPrefix("둘") })
    }

    @Test("저장하면 선이 바로 생기고, 모양 창이 떠 있어 가지 못하면 고른 줄이 지금으로 돌아온다")
    func staying() throws {
        let file = try temporaryFolder().appending(path: "가.hwpx")
        _ = try Report.make().save(to: file, allowingLoss: true)
        let document = try HancomDocument(contentsOf: file, ofType: DocumentController.type)
        document.makeWindowControllers()
        let window = try #require(document.windowControllers.first as? DocumentWindowController)
        window.window?.setContentSize(CGSize(width: 1240, height: 800))
        window.perform("view.history")
        let pane = window.workspace.sidebar.history
        try window.session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": "하나"])])
        window.pageView.refresh(contentChanged: true)
        window.workspace.sidebar.followHistory()
        #expect(!pane.rows.contains { if case .saved = $0 { true } else { false } })
        var failure: Error?
        document.save(to: file, ofType: DocumentController.type, for: .saveAsOperation) { failure = $0 }
        #expect(failure == nil)
        #expect(pane.rows.contains { if case .saved = $0 { true } else { false } })
        window.present(.charShape)
        #expect(window.trying != nil)
        window.window?.makeFirstResponder(pane.table)
        pane.table.selectRowIndexes([0], byExtendingSelection: false)
        #expect(pane.table.selectedRow == 1)
        window.dialog?.close()
        document.updateChangeCount(.changeCleared)
        document.close()
    }

    @Test("알림은 명령이 하는 말에 지워지지 않는다")
    func tellingAfterCommand() throws {
        let (bench, pane) = try open()
        for (index, text) in ["하나", "둘", "셋"].enumerated() { try write(text, at: "s1/p\(index * 2 + 3)@0", bench) }
        pane.reload()
        for (command, words) in [("char.bold", "이후의 작업 2개가 삭제되었습니다"), ("char.larger", "글자 크기")] as [(CommandID, String)] {
            pane.pick(1)
            bench.window.refreshNow()
            try bench.pick(.text("s1/p1", 0, 2))
            bench.page.setMarkedText("한", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
            bench.window.perform(command)
            turn()
            let told = bench.window.workspace.status.message?.text ?? ""
            #expect(told.contains("삭제되었습니다") && told.contains(words), "\(command): \(told)")
            bench.window.workspace.status.act?.press()
            pane.reload()
        }
    }

    /// 줄 하나를 화면을 읽어 주는 기능이 읽는 말
    private func spoken(_ pane: HistoryPane, _ row: Int) -> String? { pane.cell(row).subviews.first?.accessibilityLabel() }

    @Test("무엇이 무엇으로 바뀌었는지 말한다: 바꾼 글, 지운 글, 모양, 넣고 지운 개체, 두컴 AI가 고친 곳의 수")
    func words() throws {
        let (bench, pane) = try open()
        func run(_ name: String, _ params: [String: JSONValue]) throws { try bench.session.run([EngineOperation(name, params)]) }
        try run("text.replace", ["find": ["text": "이 문단은"], "replace": "이 글은"])
        try run("text.delete", ["from": "s1/p3@0", "to": "s1/p3@3"])
        try run("para.format", ["from": "s1/p5", "to": "s1/p5", "set": ["alignment": "center"]])
        try run("object.delete", ["object": .string(Report.picture)])
        try run("table.create", ["at": "s1/p11", "rows": 1, "columns": 1])
        pane.reload()
        let told = (1...5).map { spoken(pane, $0) ?? "" }
        #expect(told[0].hasPrefix("1번, ") && told[0].contains("이전: 문단은, 지금: 글은"), "\(told)")
        #expect(told[1].contains("이전: ") && !told[1].contains("지금: "), "\(told)")
        #expect(!told[2].contains("이전: ") && !told[2].contains("지금: ") && told[2].contains("지금까지는 Mac에서"), "\(told)")
        #expect(told[3].contains("이전: 그림") && told[4].contains("지금: 표"), "\(told)")
        #expect(spoken(pane, 0) == "문서를 연 시점, 방금")
    }

    @Test("시간이 가면 때의 글만 바뀐다. 줄과 고른 것과 초점은 그대로고, 숨어 있던 동안의 것은 다시 보일 때 맞춘다")
    func ageing() throws {
        let (bench, pane) = try open()
        try write("하나", at: "s1/p3@0", bench)
        _ = try bench.session.save(to: temporaryFolder().appending(path: "가.hwpx"), allowingLoss: true)
        pane.reload()
        bench.settle()
        bench.window.window?.makeFirstResponder(pane.table)
        let shown = { pane.descendants(Label.self).map(\.stringValue).filter { $0.hasSuffix("전") || $0.contains("방금") || $0.hasSuffix("저장") } }
        #expect(shown() == ["방금", "방금", "방금 저장"])
        let (row, selected) = (pane.table.view(atColumn: 0, row: 1, makeIfNecessary: false), pane.table.selectedRow)
        pane.tellTimes(now: .now.addingTimeInterval(125))
        #expect(shown() == ["2분 전", "2분 전", "2분 전 저장"])
        #expect(pane.table.view(atColumn: 0, row: 1, makeIfNecessary: false) === row && pane.table.selectedRow == selected && bench.window.window?.firstResponder === pane.table)
        #expect(row?.subviews.first?.accessibilityLabel() == "1번, 입력, 지금: 하나, 1쪽, 2분 전, 지금")
        bench.window.workspace.sidebar.select(.outline)
        pane.tellTimes(now: .now.addingTimeInterval(7200))
        #expect(shown() == ["2분 전", "2분 전", "2분 전 저장"])
        bench.window.workspace.sidebar.select(.history)
        #expect(shown() == ["방금", "방금", "방금 저장"])
    }

    @Test("이전 시점에 가 있는 동안 띠가 뒤에 남은 수를 말한다. 띠나 명령으로 돌아가면 치던 글자를 버리고 마지막 작업으로 간다")
    func later() throws {
        let (bench, pane) = try open()
        for (index, text) in ["하나", "둘", "셋"].enumerated() { try write(text, at: "s1/p\(index * 2 + 3)@0", bench) }
        let last = bench.session.paragraphs.map(\.text)
        let isOff = { CommandTable["edit.latest"].unavailable(in: bench.window.state) != nil }
        pane.reload()
        #expect(pane.band.isHidden && isOff())
        // ⌘Z로 돌아간 것에는 뜨지 않는다.
        bench.page.undo(nil)
        bench.window.refreshNow()
        #expect(pane.band.isHidden && isOff())
        bench.page.redo(nil)
        for way in ["띠", "명령", "⌘K"] {
            pane.pick(1)
            bench.window.refreshNow()
            bench.settle()
            #expect(!pane.band.isHidden && pane.band.descendants(Label.self).first?.stringValue == "이후 작업 2개" && !isOff())
            #expect(Screen.faults(in: pane).isEmpty, "\(Screen.faults(in: pane))")
            try Screen.shoot(bench.window.workspace, "기록-이전 시점")
            bench.window.window?.makeFirstResponder(bench.page)
            bench.page.setMarkedText("가", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
            switch way {
            case "띠": try #require(pane.band.descendants(ToolButton.self).first).press()
            case "⌘K":
                bench.window.perform("view.palette")
                bench.window.refreshNow()
                #expect(!isOff(), "찾는 창을 여는 것만으로 이후 작업이 사라지지 않는다")
                bench.window.perform("edit.latest")
            default: bench.window.perform("edit.latest")
            }
            #expect(bench.session.paragraphs.map(\.text) == last && !bench.page.hasMarkedText(), "\(way)")
            bench.window.refreshNow()
            pane.reload()
            #expect(pane.band.isHidden && isOff() && pane.table.selectedRow == 3, "\(way)")
        }
    }

    @Test("띠가 생기고 사라져도 고른 줄이 화면의 제자리에 있다. 이후 작업이 천 개여도 띠의 말이 잘리지 않는다")
    func holding() throws {
        let (bench, pane) = try open(CGSize(width: 1240, height: 560))
        for number in 1...40 { try bench.session.run([EngineOperation("para.format", ["from": "s1/p5", "to": "s1/p5", "set": ["line_spacing": ["percent": .number(Double(100 + number))]]])]) }
        pane.reload()
        bench.settle()
        let place = { (row: Int) in pane.convert(pane.table.rect(ofRow: row), from: pane.table).minY }
        for row in [22, 40] {
            // 목록의 맨 위에 걸린 줄이 아니라 가운데의 줄이다. 맨 위의 줄은 띠가 놓일 자리라 내려올 수밖에 없다.
            pane.table.scrollRowToVisible(row - 4)
            pane.table.scrollRowToVisible(row)
            bench.settle()
            let before = place(row)
            pane.pick(row)
            pane.reload()
            bench.settle()
            #expect(abs(place(row) - before) < 1, "\(row): \(before) → \(place(row))")
        }
        for count in [9, 99, 999, 1_000] {
            pane.band.show(count)
            pane.band.isHidden = false
            bench.settle()
            #expect(Screen.faults(in: pane.band).isEmpty, "\(Screen.faults(in: pane.band))")
        }
    }

    @Test("둘 다 길면 반씩 갖고, 하나가 짧으면 남는 것을 다른 쪽이 쓴다")
    func shares() {
        #expect(ChangeWords.shares([40, 50], in: 100) == [40, 50])
        #expect(ChangeWords.shares([200, 300], in: 100) == [50, 50])
        #expect(ChangeWords.shares([20, 300], in: 100) == [20, 80])
        #expect(ChangeWords.shares([300, 20], in: 100) == [80, 20])
        #expect(ChangeWords.shares([300], in: 100) == [100])
    }

    @Test("번호가 네 자리여도 이름과 때가 잘리지 않는다")
    func manySteps() throws {
        let (bench, pane) = try open()
        for number in 1...1_000 { try bench.session.run([EngineOperation("para.format", ["from": "s1/p5", "to": "s1/p5", "set": ["line_spacing": ["percent": .number(Double(100 + number % 200))]]])]) }
        pane.reload()
        bench.settle()
        let line = pane.table.view(atColumn: 0, row: pane.rows.count - 1, makeIfNecessary: true)
        let texts = line?.descendants(Label.self).map(\.stringValue) ?? []
        #expect(texts.first == "1000" && texts.contains("방금"), "\(texts)")
        #expect(Screen.faults(in: pane).isEmpty, "\(Screen.faults(in: pane))")
        try Screen.shoot(bench.window.workspace, "기록-천 개")
    }

    @Test("저장한 자리에 때를 적은 선이 있고, 고칠 수 없는 문서면 까닭을 말한다")
    func dividers() throws {
        let (bench, pane) = try open()
        try write("하나", at: "s1/p3@0", bench)
        _ = try bench.session.save(to: temporaryFolder().appending(path: "가.hwpx"), allowingLoss: true)
        bench.page.insertText("둘", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(names(pane) == ["문서를 연 시점", "입력", "저장", "입력*"], "저장한 뒤 이어 친 글은 새 줄이다")
        #expect(!pane.tableView(pane.table, shouldSelectRow: 2))
        for (look, appearance) in Screen.appearances {
            bench.window.window?.appearance = NSAppearance(named: appearance)
            try bench.session.run([EngineOperation("text.delete", ["from": "s1/p5@0", "to": "s1/p5@4"])])
            pane.reload()
            bench.settle()
            try Screen.shoot(bench.window.workspace.sidebar, "기록-\(look)")
        }
        let locked = Bench(try EngineSession(opening: fixture("distributed.hwp")))
        locked.resize(CGSize(width: 1240, height: 800))
        locked.window.perform("view.history")
        #expect(locked.window.workspace.sidebar.history.descendants(Label.self).contains { !$0.isHidden && $0.stringValue.contains("편집할 수 없는 문서") })
    }

    @Test("한 문단을 이어 치면 줄이 하나고, 탭을 열어 두어도 치는 시간이 닫았을 때와 비슷하다")
    func typing() throws {
        let session = try Report.make()
        try session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": .string((1...6600).map { "\($0)째 줄" }.joined(separator: "\n") + "\n")])])
        let bench = Bench(session)
        bench.resize(CGSize(width: 1240, height: 800))
        try bench.pick(.caret("s1/p3300"))
        func typed() -> Double {
            var all: [Double] = []
            for _ in 0..<30 {
                let start = Date.now
                bench.page.insertText("가", replacementRange: NSRange(location: NSNotFound, length: 0))
                bench.window.refreshNow()
                all.append(Date.now.timeIntervalSince(start))
            }
            return all.sorted()[27]
        }
        // 재는 사이에 기계가 바빴던 것은 우리 탓이 아니다. 세 번 가운데 가장 빠른 것끼리 견준다. 탭이 느리게 했다면 세 번 모두 느리다.
        func best() -> Double { (0..<3).map { _ in typed() }.min()! }
        let closed = best()
        bench.window.perform("view.history")
        let open = best()
        print("글자 하나: 닫고 \(closed), 열고 \(open)")
        #expect(open < closed * 1.5 + 0.01)
        let pane = bench.window.workspace.sidebar.history
        pane.reload()
        #expect(names(pane).filter { $0.hasPrefix("입력") }.count == 1, "\(names(pane))")
    }
}
