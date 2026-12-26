import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 서식 맞추기
@MainActor
struct LookMatchTests {
    /// ㅇ 여섯 가운데 둘이 크고 하나는 붉다. "1." 둘은 모양이 같다.
    private func uneven() throws -> EngineSession {
        let own = try EngineSession(newDocument: "hwpx")
        try own.run([EngineOperation("text.insert", ["at": "s1/p1", "text": "1. 배경\nㅇ 하나\nㅇ 둘\nㅇ 셋\nㅇ 넷\n1. 내용\nㅇ 다섯\nㅇ 여섯\n보통 글"])])
        for at in ["s1/p3", "s1/p7"] { try own.run([EngineOperation("char.format", ["from": .string(at), "to": .string(at), "set": ["size": "15pt", "bold": true]])]) }
        try own.run([EngineOperation("char.format", ["from": "s1/p5", "to": "s1/p5", "set": ["color": "#FF0000"]])])
        return own
    }

    @Test("모양이 갈린 묶음이 앞에 오고, 기준과 바꿀 곳은 사람이 고른다. 단추는 할 일을 말하고 되돌리기는 한 번이다")
    func choosing() throws {
        let session = try uneven()
        var match = LookMatch(session.alike(gaps: false))
        #expect(match.splits == 1 && match.kins.map(LookMatch.name) == ["본문 · ㅇ", "본문 · 1.", "본문 · 기호 없음"])
        let kin = try #require(match.kin)
        #expect(kin.looks.map { LookMatch.told($0, in: kin) } == ["10pt 검정", "15pt 진하게 검정", "10pt 빨강"], "\(kin.looks.map { LookMatch.told($0, in: kin) })")
        // 권하지 않는다.
        #expect(match.base == nil && match.marked.isEmpty && match.candidates.isEmpty && match.operation(gaps: false) == nil && match.action == "맞추기")
        match.setBase(0)
        #expect(match.candidates.map(\.paragraph.at) == ["s1/p3", "s1/p7", "s1/p5"] && match.marked.isEmpty)
        match.toggle("s1/p7")
        match.toggle("s1/p3")
        match.toggle("s1/p2")
        #expect(match.marked == ["s1/p3", "s1/p7"] && match.action == "2곳을 10pt 검정으로 맞추기", "\(match.action)")
        // 기준을 바꾸면 그 모양의 문단은 바꿀 것이 없다.
        match.setBase(1)
        #expect(match.marked.isEmpty)
        match.setBase(0)
        match.toggleAll()
        #expect(match.marksAll && match.marked.count == 3)
        match.toggle("s1/p5")
        try session.run([try #require(match.operation(gaps: false))])
        match.renew(session.alike(gaps: false))
        #expect(match.kin?.looks.count == 2 && match.base == 0 && match.marked.isEmpty)
        session.undo()
        match.renew(session.alike(gaps: false))
        #expect(match.kin?.looks.count == 3)
    }

    @Test("문서가 바뀌면 다시 세고, 그대로 있는 곳의 체크만 남긴다")
    func renewing() throws {
        let session = try uneven()
        var match = LookMatch(session.alike(gaps: false))
        match.setBase(0)
        match.toggleAll()
        // 글을 고친 문단의 체크는 풀리고 나머지는 남는다.
        try session.run([EngineOperation("text.insert", ["at": "s1/p7", "text": " 더"])])
        match.renew(session.alike(gaps: false))
        #expect(match.base == 0 && match.marked == ["s1/p3", "s1/p5"])
        // 앞에 문단이 끼면 같은 주소가 다른 글이다.
        try session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": "앞\n"])])
        match.renew(session.alike(gaps: false))
        #expect(match.marked.isEmpty)
        // 같은 글의 문단이 끼면 어느 것이 고른 것인지 알 수 없다.
        match.setBase(0)
        match.toggleAll()
        #expect(match.marked.contains("s1/p4"))
        try session.run([EngineOperation("text.insert", ["at": "s1/p4@0", "text": "ㅇ 둘\n"])])
        match.renew(session.alike(gaps: false))
        #expect(!match.marked.contains("s1/p4") && !match.marked.contains("s1/p5"))
        session.undo()
        match = LookMatch(session.alike(gaps: false))
        // 묶음이 없어지면 처음처럼 고른다.
        try session.run([EngineOperation("para.delete", ["from": "s1/p3", "to": "s1/p6"]), EngineOperation("para.delete", ["from": "s1/p8", "to": "s1/p9"])])
        match.renew(session.alike(gaps: false))
        #expect(match.splits == 0 && match.chosen == nil && match.base == nil)
        #expect(LookMatch(try EngineSession(newDocument: "hwpx").alike(gaps: false)).kins.isEmpty)
    }

    @Test("앞부분만 같은 긴 문단은 다른 문단이다")
    func longWords() throws {
        let session = try EngineSession(newDocument: "hwpx")
        let long = "ㅇ " + String(repeating: "똑같은 앞부분을 길게 적는다 ", count: 6)
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string("ㅇ 기준\n\(long)하나\n\(long)둘")])])
        for at in ["s1/p2", "s1/p3"] { try session.run([EngineOperation("char.format", ["from": .string(at), "to": .string(at), "set": ["size": "15pt"]])]) }
        var match = LookMatch(session.alike(gaps: false))
        match.setBase(1)
        match.toggle("s1/p3")
        #expect(match.marked == ["s1/p3"])
        // 앞에 문단이 끼어 첫째 긴 문단이 셋째 자리로 왔다.
        try session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": "머리\n"])])
        match.renew(session.alike(gaps: false))
        #expect(match.marked.isEmpty)
    }

    @Test("기호 없는 글만 갈렸으면 고를 묶음을 정해 두지 않는다")
    func unmarked() throws {
        let session = try EngineSession(newDocument: "hwpx")
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": "제목\n본문이다\nㅇ 하나\nㅇ 둘"])])
        try session.run([EngineOperation("char.format", ["from": "s1/p1", "to": "s1/p1", "set": ["size": "20pt"]])])
        let match = LookMatch(session.alike(gaps: false))
        #expect(match.splits == 1 && match.chosen == nil && match.summary == "같은 기호로 시작하는 글은 모양이 모두 같습니다")
    }

    @Test("간격까지 견주면 모양이 더 갈리고, 그 차이를 말한다")
    func gaps() throws {
        let session = try uneven()
        try session.run([EngineOperation("para.format", ["from": "s1/p8", "to": "s1/p8", "set": ["space_before": "5pt", "line_spacing": ["percent": 180]]])])
        #expect(LookMatch(session.alike(gaps: false)).kin?.looks.count == 3)
        var match = LookMatch(session.alike(gaps: true))
        let kin = try #require(match.kin)
        let told = kin.looks.map { LookMatch.told($0, in: kin) }
        #expect(told.contains("10pt 검정 줄 간격 180% 위 5pt"), "\(told)")
        match.setBase(0)
        match.toggle("s1/p8")
        try session.run([try #require(match.operation(gaps: true))])
        #expect(LookMatch(session.alike(gaps: true)).kin?.looks.count == 3)
    }

    @Test("언어마다 글꼴이 달라도 글꼴의 이름으로 가려 말한다")
    func fonts() throws {
        let session = try EngineSession(newDocument: "hwpx")
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": "□ 하나\n□ 둘\n□ 셋"])])
        for (at, hangul, latin) in [("s1/p1", "맑은 고딕", "Arial"), ("s1/p2", "함초롬돋움", "Times New Roman"), ("s1/p3", "함초롬돋움", "Arial")] {
            try session.run([EngineOperation("char.format", ["from": .string(at), "to": .string(at), "set": ["font": ["hangul": .string(hangul), "latin": .string(latin)]]])])
        }
        let kin = try #require(LookMatch(session.alike(gaps: false)).kin)
        #expect(kin.looks.map { LookMatch.told($0, in: kin) } == ["10pt 맑은 고딕", "10pt 함초롬돋움", "10pt 함초롬돋움"])
        try session.run([EngineOperation("para.delete", ["from": "s1/p1", "to": "s1/p1"])])
        let left = try #require(LookMatch(session.alike(gaps: false)).kin)
        #expect(left.looks.map { LookMatch.told($0, in: left) } == ["10pt · 그 밖의 모양", "10pt · 그 밖의 모양"])
    }

    @Test("창에서 고르는 대로 본문의 그곳이 보이고, 맞추면 본문이 바뀌고 창은 남는다. 본문을 고치면 다시 센다")
    func panel() throws {
        let bench = Bench(try uneven())
        bench.resize(CGSize(width: 1240, height: 800))
        bench.window.perform("format.match")
        let view = try #require(bench.window.looks?.view)
        let tables = view.descendants(NSTableView.self)
        #expect(tables.count == 3 && tables[0].selectedRow == 0 && tables[1].selectedRow == -1 && tables[1].numberOfRows == 3 && tables[2].numberOfRows == 0)
        let apply = try #require(view.descendants(PushButton.self).first { $0.keyEquivalent == "\r" })
        #expect(!apply.isEnabled && apply.title == "맞추기")
        try shoot(view, "서식 맞추기-처음")
        tables[1].selectRowIndexes([0], byExtendingSelection: false)
        #expect(tables[2].numberOfRows == 3 && view.match.marked.isEmpty)
        // 줄을 고르면 본문에서 그 문단이 골라지고, Space가 체크한다.
        func press(_ code: UInt16, _ text: String) throws { tables[2].keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))) }
        tables[2].selectRowIndexes([1], byExtendingSelection: false)
        #expect(bench.session.chosenParagraphs == ["s1/p7"])
        try press(0x31, " ")
        #expect(view.match.marked == ["s1/p7"] && apply.isEnabled && apply.title == "1곳을 10pt 검정으로 맞추기" && tables[2].selectedRow == 1)
        let all = try #require(view.descendants(CheckBox.self).first { $0.title == "바꿀 곳 모두" })
        #expect(all.state == .mixed)
        all.sendAction(all.action, to: all.target)
        #expect(view.match.marked.count == 3 && all.state == .on)
        try shoot(view, "서식 맞추기")
        try shoot(bench.window.workspace, "서식 맞추기-본문")
        let recorded = bench.session.recorded
        apply.sendAction(apply.action, to: apply.target)
        #expect(bench.session.recorded == recorded + 1 && view.match.splits == 0 && !apply.isEnabled && bench.window.looks != nil)
        #expect(view.descendants(NSTextField.self).contains { $0.stringValue.hasPrefix("3곳을 맞췄습니다") })
        try shoot(view, "서식 맞추기-맞춘 뒤")
        // 본문에서 되돌리면 창이 따라온다. 다른 대화상자를 열어도 그대로 있다.
        bench.window.perform("edit.undo")
        view.renew()
        #expect(view.match.splits == 1)
        bench.window.present(.goTo)
        #expect(bench.window.looks != nil && bench.window.dialog != nil)
        bench.window.dialog?.close()
        // Esc로 닫는다. 다시 부르면 새로 연다.
        try press(0x35, "\u{1b}")
        #expect(bench.window.looks == nil)
        bench.window.perform("format.match")
        #expect(bench.window.looks != nil)
        bench.window.close()
        #expect(bench.window.looks == nil)
    }

    @Test("빈 문서와 모양이 고른 문서는 그렇다고 말한다")
    func nothing() throws {
        for (text, said) in [("", "글이 있는 문단이 아직 없습니다."), ("ㅇ 하나\nㅇ 둘", "모양이 다른 묶음이 없습니다"), ("\u{F02B1} 하나\n\u{F02B2} 둘", "본문 · 그림 글머리")] {
            let session = try EngineSession(newDocument: "hwpx")
            if !text.isEmpty { try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string(text)])]) }
            let bench = Bench(session)
            bench.window.perform("format.match")
            let view = try #require(bench.window.looks?.view)
            view.layoutSubtreeIfNeeded()
            #expect(view.descendants(NSTextField.self).contains { $0.stringValue == said && !$0.isHiddenOrHasHiddenAncestor })
            try shoot(view, "서식 맞추기-\(text.isEmpty ? "빈 문서" : said == "본문 · 그림 글머리" ? "그림 글머리" : "고른 문서")")
            bench.window.looks?.close()
        }
    }

    @Test("고른 문단이 창에 가리면 넓은 쪽으로 나오게 본문을 굴린다")
    func uncovering() {
        let (seen, cover) = (CGRect(x: 0, y: 0, width: 1000, height: 800), CGRect(x: 300, y: 100, width: 640, height: 480))
        // 창 위에 220이 남고 아래에 100이 남는다. 글의 아래 끝이 창의 위 끝보다 12 위로 온다.
        #expect(LookMatchPanel.shift(for: CGRect(x: 100, y: 400, width: 400, height: 20), under: cover, in: seen) == 192)
        #expect(LookMatchPanel.shift(for: CGRect(x: 100, y: 400, width: 100, height: 20), under: cover, in: seen) == 0)
        let high = cover.offsetBy(dx: 0, dy: 200)
        #expect(LookMatchPanel.shift(for: CGRect(x: 100, y: 400, width: 400, height: 20), under: high, in: seen) == -132)
        // 나올 자리가 없으면 그대로 둔다.
        #expect(LookMatchPanel.shift(for: CGRect(x: 100, y: 200, width: 400, height: 300), under: cover, in: seen) == 0)
    }

    /// 창을 띄우고 첫 모양을 기준으로, 이 문단들을 바꿀 곳으로 고른다.
    private func opened(_ bench: Bench, marking: [Int]) throws -> (LookMatchView, tables: [NSTableView], apply: PushButton) {
        bench.window.perform("format.match")
        let view = try #require(bench.window.looks?.view)
        let tables = view.descendants(NSTableView.self)
        tables[1].selectRowIndexes([0], byExtendingSelection: false)
        for row in marking { try press(tables[2], row) }
        return (view, tables, try #require(view.descendants(PushButton.self).first { $0.keyEquivalent == "\r" }))
    }

    /// 줄을 고르고 Space를 누른다.
    private func press(_ table: NSTableView, _ row: Int) throws {
        table.selectRowIndexes([row], byExtendingSelection: false)
        table.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: 0x31)))
    }

    private func wait(_ done: () -> Bool) {
        let end = Date(timeIntervalSinceNow: 5)
        while !done(), Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }
    }

    private func says(_ view: NSView, _ text: String) -> Bool { view.descendants(NSTextField.self).contains { $0.stringValue.contains(text) && !$0.isHiddenOrHasHiddenAncestor } }

    @Test("본문이 바뀌고 다시 세기 전에 눌러도 다른 문단을 바꾸지 않는다")
    func stale() throws {
        let bench = Bench(try uneven())
        let (view, tables, apply) = try opened(bench, marking: [0])
        #expect(view.match.marked == ["s1/p3"])
        // 앞에 문단이 끼어 주소가 하나씩 밀렸다.
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": "큰 제목\n"])])
        bench.page.refresh(contentChanged: true)
        let recorded = bench.session.recorded
        apply.sendAction(apply.action, to: apply.target)
        #expect(bench.session.recorded == recorded && says(view, "본문이 바뀌어 다시 셌습니다") && view.match.marked.isEmpty)
        // 줄을 골라 가는 것도 그 글이 있는 곳이다.
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": "또 하나\n"])])
        bench.page.refresh(contentChanged: true)
        tables[2].selectRowIndexes([1], byExtendingSelection: false)
        #expect(bench.session.chosenParagraphs != ["s1/p8"])
        // 되돌린 뒤에는 맞췄다는 말이 남지 않는다.
        try press(tables[2], 0)
        apply.sendAction(apply.action, to: apply.target)
        #expect(says(view, "1곳을 맞췄습니다"))
        bench.window.perform("edit.undo")
        wait { !says(view, "맞췄습니다") }
        #expect(!says(view, "맞췄습니다") && view.match.kin?.looks.count == 3)
    }

    @Test("모양 창이 입혀 보는 동안의 모양은 세지 않고, 그동안 할 수 없는 까닭을 말한다")
    func trying() throws {
        let bench = Bench(try uneven())
        let (view, tables, apply) = try opened(bench, marking: [0])
        bench.window.present(.charShape)
        let dialog = try #require(bench.window.dialog)
        #expect(bench.window.trying != nil)
        try Hand(view: dialog.view).set("크기", "30")
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
        let before = view.match
        apply.sendAction(apply.action, to: apply.target)
        #expect(says(view, "모양 창에서") && view.match == before)
        tables[2].selectRowIndexes([1], byExtendingSelection: false)
        #expect(says(view, "모양 창에서"))
        dialog.close()
        wait { !says(view, "모양 창에서") }
        #expect(view.match == before)
    }

    @Test("간격까지 볼지를 바꿔도 고른 것이 남고, 긴 말은 단추를 늘리지 않는다")
    func scope() throws {
        let session = try uneven()
        try session.run([EngineOperation("para.format", ["from": "s1/p2", "to": "s1/p4", "set": ["space_before": "5pt", "line_spacing": ["percent": 180]]])])
        let bench = Bench(session)
        let (view, _, apply) = try opened(bench, marking: [0, 1])
        let marked = view.match.marked
        let scope = try #require(view.descendants(TabStrip.self).first)
        scope.select(1)
        #expect(view.match.marked == marked && view.match.base != nil && marked.count == 2, "\(view.match.marked)")
        #expect(apply.title == "2곳을 고른 모양으로 맞추기", "\(apply.title)")
        view.layoutSubtreeIfNeeded()
        #expect(view.fittingSize.width <= 640, "\(view.fittingSize.width)")
        try shoot(view, "서식 맞추기-간격까지")
        scope.select(0)
        #expect(view.match.marked == marked && view.match.base == 0)
    }

    @Test("체크하면 읽어 주는 기능에게 말하고, 남색과 흰 글자의 보기도 읽힌다")
    func spoken() throws {
        let session = try uneven()
        for (at, color) in [("s1/p4", "#1F3864"), ("s1/p8", "#FFFFFF")] { try session.run([EngineOperation("char.format", ["from": .string(at), "to": .string(at), "set": ["color": .string(color)]])]) }
        let bench = Bench(session)
        var heard: [String] = []
        let (listens, post) = (Announcer.isListening, Announcer.post)
        (Announcer.isListening, Announcer.post) = ({ true }, { text, _ in heard.append(text) })
        defer { (Announcer.isListening, Announcer.post) = (listens, post) }
        let (view, tables, _) = try opened(bench, marking: [0, 1])
        try press(tables[2], 1)
        #expect(heard.suffix(3) == ["체크함, 모두 1곳", "체크함, 모두 2곳", "체크 풂, 모두 1곳"], "\(heard)")
        try shoot(view, "서식 맞추기-색")
        // 모양이 하나인 묶음에는 묻지 않는다.
        tables[0].selectRowIndexes([1], byExtendingSelection: false)
        #expect(says(view, "이 묶음은 모양이 모두 같습니다") && !says(view, "어느 모양으로"))
    }

    private func shoot(_ view: NSView, _ name: String) throws {
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
        view.layoutSubtreeIfNeeded()
        #expect(Screen.faults(in: view).isEmpty, "\(name): \(Screen.faults(in: view))")
        try Screen.shoot(view, name)
    }
}
