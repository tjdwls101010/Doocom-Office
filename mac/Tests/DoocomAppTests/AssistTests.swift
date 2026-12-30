import AppKit
import Testing

@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 대본대로 움직이는 가짜 AI(`apps/cli/tests/fake_ai.py`)를 물린 두컴 AI의 화면. 소켓과 `doocom mcp`는 진짜다.
@MainActor
@Suite(.serialized)
struct AssistTests {
    @MainActor
    fileprivate struct Stage {
        let bench: Bench
        let folder: URL
        var window: DocumentWindowController { bench.window }
        var panel: AssistPanel { window.workspace.assist! }
        var assistant: Assistant { window.assistant! }

        /// 이만큼 될 때까지 실행 고리를 돌린다.
        func wait(_ what: String, _ done: () -> Bool) {
            let end = Date(timeIntervalSinceNow: 20)
            while !done(), Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }
            #expect(done(), "\(what): \(assistant.turns)")
        }

        /// 주 액터의 다른 일(파일 읽기의 끝)을 기다린다. 시험이 양보해야 그것이 돈다.
        func yield(_ what: String, _ done: () -> Bool) async throws {
            let end = Date(timeIntervalSinceNow: 20)
            while !done(), Date() < end { try await Task.sleep(for: .milliseconds(10)) }
            #expect(done(), "\(what)")
        }

        func finish() { wait("답이 끝나지 않는다") { !assistant.isWorking } }
        func send(_ text: String) {
            panel.composer.text = text
            panel.composer.onSend(text)
        }
        func touch(_ name: String) { FileManager.default.createFile(atPath: folder.appending(path: name).path, contents: nil) }
        func has(_ name: String) -> Bool { FileManager.default.fileExists(atPath: folder.appending(path: name).path) }
        /// AI 메뉴를 열었을 때 나오는 모델들. 고른 것은 ✓, 고를 수 없는 줄은 –다.
        func menu() throws -> [String] {
            let popUp = DocumentWindowController.popUp
            defer { DocumentWindowController.popUp = popUp }
            var opened: NSMenu?
            DocumentWindowController.popUp = { own, _, _ in opened = own }
            panel.composer.onAgent(panel)
            let models = try #require(opened?.items.first { $0.title.hasSuffix("의 모델") }?.submenu)
            return models.items.map { $0.isSeparatorItem ? "—" : $0.isSectionHeader ? "[\($0.title)]" : $0.title + ($0.state == .on ? " ✓" : "") + ($0.isEnabled ? "" : " –") }
        }
        func read(_ name: String) -> String { (try? String(contentsOf: folder.appending(path: name), encoding: .utf8)) ?? "" }
    }

    /// 모델을 물은 AI들
    private actor Asked {
        var kinds: [String] = []
        func add(_ kind: String) { kinds.append(kind) }
    }

    /// 가짜 AI를 이 Mac의 AI인 것처럼 두고 두컴 AI를 연 창
    fileprivate func open(_ script: String, _ session: EngineSession? = nil, size: CGSize = CGSize(width: 1300, height: 860), statuses: [AssistAgent.Status] = [.signedIn, .signedOut], isReady: Bool = true, looksSlowly: Bool = false) throws -> Stage {
        let folder = try temporaryFolder()
        try script.write(to: folder.appending(path: "script"), atomically: true, encoding: .utf8)
        let fake = folder.appending(path: "claude")
        try FileManager.default.copyItem(at: URL(filePath: #filePath).appending(path: "../../../../apps/cli/tests/fake_ai.py").standardized, to: fake)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: fake.path)
        let center = AssistCenter(folder: folder.appending(path: "ai"))
        let agents = AssistAgents(path: "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin", agents: zip(["claude", "codex"], statuses).map { AssistAgent(kind: $0, program: fake.path, status: $1, plan: $0 == "claude" ? "max" : nil, login: "\($0) login", model: $0 == "claude" ? "sonnet" : nil, effort: "low") })
        if looksSlowly {
            center.search = { _ in
                try? await Task.sleep(for: .milliseconds(300))
                return agents
            }
        } else { center.pretend(agents) }
        center.list = { _, _, _ in [] }
        AssistCenter.shared = center
        let bench = Bench(try session ?? Report.make())
        bench.window.preferences.assistIsReady = isReady
        if looksSlowly { bench.window.preferences.assistAgent = "claude" }
        bench.window.preferences.assistIsOn = true
        bench.resize(size)
        bench.window.perform("view.assist")
        bench.window.workspace.layoutSubtreeIfNeeded()
        return Stage(bench: bench, folder: folder)
    }

    fileprivate static let edits = #"""
        call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p5", "text": "지금까지는 Mac에서 한글 문서를 고치려면 다른 컴퓨터를 빌려야 했다. 영문과 5678 같은 숫자도 섞어 둔다."}}, {"do": "text.insert", "with": {"at": "s1/p7/t1/r2c3/p1", "text": "진행"}}, {"do": "char.format", "with": {"from": "s1/p11", "to": "s1/p13", "set": {"bold": true}}}, {"do": "para.delete", "with": {"from": "s1/p9", "to": "s1/p9", "objects": true}}]}
        say **세 곳**을 고쳤습니다. 숫자는 [s1/p5]에서 확인해 주세요.
        """#

    @Test("부탁하면 고치고, 번호가 붙은 카드와 종이 위의 표시가 같은 곳을 말한다")
    func answers() throws {
        let stage = try open(Self.edits)
        #expect(stage.window.window?.firstResponder === stage.panel.composer.input, "열면 바로 적을 수 있다")
        let before = stage.bench.session.recorded
        stage.send("다듬어 줘")
        stage.finish()
        let turn = try #require(stage.assistant.turns.last)
        #expect(turn.state == .done && turn.answer.contains("고쳤습니다"))
        // 사실 줄은 엔진이 센 것이다.
        #expect(turn.facts?.contains("숫자 1곳이 바뀜: 1234 → 5678") == true, "\(turn.facts ?? "")")
        #expect(stage.bench.session.recorded == before + 1, "되돌리기 하나다")
        let spots = try #require(stage.assistant.report?.spots)
        let marks = stage.bench.session.reviewMarks(onPages: 0...(stage.bench.session.pageCount - 1))
        #expect(Set(marks.map(\.number)).isSubset(of: Set(spots.map(\.number))) && marks.count >= 3, "\(marks)")
        try Screen.shoot(stage.window.workspace, "assist-result")
        // 번호는 고른 곳에만 있고, 여백에 있어 고친 줄의 글자를 가리지 않는다.
        let paper = stage.window.pageView
        #expect(paper.reviewMarks.badges.isEmpty && !paper.reviewMarks.hits.isEmpty)
        var badges: [(id: UInt64, rect: CGRect)] = []
        for spot in spots {
            stage.panel.open(spot)
            stage.bench.settle()
            try Screen.shoot(stage.window.workspace, "assist-result-\(spot.number)")
            #expect(paper.reviewMarks.badges.allSatisfy { $0.id == spot.id })
            badges += paper.reviewMarks.badges
        }
        stage.panel.open(nil)
        #expect(badges.count >= 3)
        for badge in badges {
            guard let line = marks.first(where: { $0.id == badge.id })?.line else { continue }
            // 칸 사이의 틈은 번호보다 1포인트 안쪽으로 좁을 수 있다.
            #expect(badge.rect.maxX <= paper.viewRect(line).minX + 1, "\(badge)")
        }
        // 하나를 확인하면 표시가 하나 줄고 문서는 그대로다.
        let text = stage.bench.session.paragraphs(from: "s1/p5", limit: 1).first?.text
        stage.assistant.accept([spots[0]])
        #expect(stage.assistant.report?.spots.count == spots.count - 1 && stage.bench.session.recorded == before + 1)
        #expect(stage.bench.session.paragraphs(from: "s1/p5", limit: 1).first?.text == text)
        // ⌘Z는 부탁을 통째로 되돌리고 표시도 걷힌다. 다시 실행하면 돌아온다.
        stage.bench.settle()
        stage.window.perform("edit.undo")
        #expect(stage.assistant.report == nil)
        stage.bench.settle()
        stage.window.perform("edit.redo")
        #expect(stage.assistant.report?.spots.isEmpty == false)
        stage.assistant.revert(nil)
        // 이미 수락한 1번은 남고, 확인하지 않은 것만 되돌린다.
        let now = { (at: String) in stage.bench.session.paragraphs(from: at, limit: 1).first?.text ?? "" }
        #expect(stage.assistant.report == nil && now("s1/p5") == text && now("s1/p9").contains("받은 자리에서"), "\(now("s1/p9"))")
    }

    @Test("많이 채웠으면 여덟 줄만 보이고, 펼친 줄에도 초점이 간다")
    func manyParts() throws {
        let session = try EngineSession(newDocument: "hwpx", template: "plan")
        let ops = (session.unfilled?.places ?? []).filter { !$0.contains("@") }.map { #"{"do": "text.rewrite", "with": {"at": "\#($0)", "text": "쓴 글"}}"# }
        let stage = try open("call edit {\"ops\": [\(ops.joined(separator: ", "))]}\nsay 채웠습니다.", session)
        stage.send("채워 줘")
        stage.finish()
        let spot = try #require(stage.assistant.report?.spots.first)
        stage.panel.open(spot)
        stage.window.workspace.layoutSubtreeIfNeeded()
        let card = try #require(stage.panel.descendants(ChangeCard.self).first { !$0.isHiddenOrHasHiddenAncestor })
        let rows = card.descendants(PartRow.self)
        #expect(rows.count == spot.parts.count && rows.count > 10 && rows.filter { !$0.isHidden }.count == 8)
        let more = try #require(card.descendants(ToolButton.self).first { $0.title.hasSuffix("더 보기") })
        more.sendAction(more.action, to: more.target)
        #expect(rows.allSatisfy { !$0.isHidden } && stage.window.window?.firstResponder === rows[8] && rows[7].nextKeyView === rows[8])
    }

    @Test("빈 문서와 템플릿에서는 메모를 받는다. 할 일을 누르면 보내지 않고 입력칸에 말이 들어간다")
    func drafts() throws {
        for (template, hello, first) in [(nil, "무엇을\n쓸까요?", "메모로 보고서 쓰기"), ("minutes", "무엇으로\n채울까요?", "메모로 이 템플릿 채우기")] as [(String?, String, String)] {
            let stage = try open("say 네", try EngineSession(newDocument: "hwpx", template: template))
            let panel = stage.panel
            #expect(panel.descendants(NSTextField.self).contains { $0.stringValue == hello } && panel.composer.input.placeholder == "메모를 붙이거나 파일을 끌어 놓으세요")
            try Screen.shoot(stage.window.workspace, "assist-\(template ?? "blank")")
            let row = try #require(panel.descendants(IdeaRow.self).first)
            #expect(row.accessibilityLabel() == first)
            panel.composer.text = "10월 3일 회의"
            _ = row.accessibilityPerformPress()
            #expect(!stage.assistant.isWorking && !stage.assistant.hasTalk && panel.composer.text.hasSuffix("줘.\n\n10월 3일 회의"), "\(panel.composer.text)")
            #expect(stage.window.window?.firstResponder === panel.composer.input && panel.composer.input.selectedRange().location == panel.composer.text.utf16.count)
            // ⌘Z는 본문이 아니라 방금 넣은 말부터 되돌린다.
            #expect(panel.composer.input.takes("edit.undo"))
            panel.composer.input.undo(nil)
            #expect(panel.composer.text == "10월 3일 회의")
            _ = row.accessibilityPerformPress()
            // 두 번 눌러도 말이 겹치지 않는다.
            _ = row.accessibilityPerformPress()
            #expect(panel.composer.text.components(separatedBy: "아래 내용으로").count == 2)
            // 다른 할 일을 누르면 앞의 말이 바뀐다. 사람이 적은 메모는 남는다.
            guard template == nil else { continue }
            _ = try #require(panel.descendants(IdeaRow.self).dropFirst().first).accessibilityPerformPress()
            #expect(panel.composer.text == "아래 내용으로 공문을 써 줘.\n\n10월 3일 회의")
        }
    }

    @Test("템플릿을 채운 것은 카드에서 한 줄이고, 펼치면 곳마다 그리로 간다. 새 문서를 만든 것도 한 줄이다")
    func filling() throws {
        let fill = #"call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p4", "text": "□ 정보화 교육이 모자라다"}}, {"do": "text.rewrite", "with": {"at": "s1/p5", "text": "ㅇ 현황: 이수율 42%"}}, {"do": "para.delete", "with": {"from": "s1/p6", "to": "s1/p6"}}, {"do": "field.fill", "with": {"field": {"name": "작성 부서"}, "text": "기획과"}}]}"#
        let stage = try open(fill + "\nsay 채웠습니다.", try EngineSession(newDocument: "hwpx", template: "plan"))
        stage.send("채워 줘")
        stage.finish()
        let spot = try #require(stage.assistant.report?.spots.first)
        #expect(stage.assistant.report?.spots.count == 1 && spot.kind == .filled && spot.count == 4)
        #expect(stage.assistant.turns.last?.facts == "아직 채우지 않은 곳 16곳(1쪽부터) · 보기 값이 남은 표나 차트 2개 · 쪽수, 서식, 원래 있던 숫자는 그대로입니다", "\(stage.assistant.turns.last?.facts ?? "")")
        let card = try #require(stage.panel.descendants(ChangeCard.self).first { !$0.isHiddenOrHasHiddenAncestor })
        #expect(card.descendants(DiffLines.self).contains { $0.lines.map(\.text) == ["템플릿 채우기 · 4곳"] })
        stage.panel.open(spot)
        stage.window.workspace.layoutSubtreeIfNeeded()
        let parts = card.descendants(PartRow.self)
        #expect(parts.map(\.title) == ["기획과", "□ 정보화 교육이 모자라다", "ㅇ 현황: 이수율 42%", "지운 문단"], "\(parts.map(\.title))")
        try Screen.shoot(stage.window.workspace, "assist-filled")
        parts[2].sendAction(parts[2].action, to: parts[2].target)
        #expect(stage.bench.session.place?.from.hasPrefix("s1/p5") == true)
        stage.assistant.revert([spot])
        #expect(stage.assistant.report == nil && stage.bench.session.unfilled?.count == 20)

        let made = try open(#"call edit {"ops": [{"do": "document.start", "with": {"template": "plan"}}]}"# + "\n" + fill + "\nsay 썼습니다.", try EngineSession(newDocument: "hwpx"))
        made.send("계획서 써 줘")
        made.finish()
        let begun = try #require(made.assistant.report?.spots.first)
        #expect(made.assistant.report?.spots.count == 1 && begun.kind == .begun && ReviewWords.summary(begun).hasPrefix("새 문서 · "), "\(ReviewWords.summary(begun))")
        #expect(made.assistant.turns.last?.facts == "새 문서 2쪽 · 아직 채우지 않은 곳 16곳(1쪽부터) · 보기 값이 남은 표나 차트 2개", "\(made.assistant.turns.last?.facts ?? "")")
        made.panel.open(begun)
        made.window.workspace.layoutSubtreeIfNeeded()
        try Screen.shoot(made.window.workspace, "assist-begun")
        made.assistant.revert([begun])
        #expect(made.bench.session.stage == .blank && made.assistant.report == nil)
    }

    @Test("일하는 동안 한 말은 끝난 답에 남지 않는다")
    func dropsNarration() throws {
        let stage = try open("say 표를 살펴보겠습니다.\ncall edit {\"ops\": [{\"do\": \"text.rewrite\", \"with\": {\"at\": \"s1/p8\", \"text\": \"효과\"}}]}\nsay 겹치는지 확인하고 있습니다.\ncall read {\"view\": \"lines\"}\nsay 제목을 줄였습니다.")
        stage.send("줄여 줘")
        stage.finish()
        #expect(stage.assistant.turns.last?.answer == "제목을 줄였습니다.")
    }

    @Test("도구를 부른 것이 그 앞의 말보다 먼저 닿아도, 하던 말은 답에 남지 않는다")
    func dropsLateNarration() throws {
        let stage = try open("hold\nsay 겹치는지 확인하고 있습니다.\ncall read {\"view\": \"lines\"}\nflush\nsay 제목은 그대로입니다.")
        stage.send("제목이 겹쳐?")
        stage.finish()
        #expect(stage.assistant.turns.last?.answer == "제목은 그대로입니다.")
    }

    @Test("답이 끝난 뒤 요청 칸에서 거꾸로 가면 고친 곳의 목록에 닿는다")
    func reachesCard() throws {
        let stage = try open(Self.edits)
        stage.send("다듬어")
        stage.finish()
        stage.bench.settle()
        var (own, seen): (NSView?, [String]) = (stage.panel.composer.input, [])
        for _ in 0..<12 {
            own = own?.previousValidKeyView
            seen.append(own.map { "\(Swift.type(of: $0)) \($0.accessibilityLabel() ?? "")" } ?? "없음")
        }
        #expect(seen.prefix(8).contains { $0.contains("ChangeRow") }, "\(seen)")
    }

    @Test("종이에 뜬 판에서 AI의 고침을 하나씩 확인한다. 수락과 되돌리기 뒤에 본문은 그 자리에 있고, 답하는 중의 ⎋는 판만 거두고 답을 멈추지 않는다")
    func peeking() throws {
        let stage = try open(#"""
            call edit {"ops": [{"do": "text.replace", "with": {"find": {"text": "편집기를"}, "replace": "도구를"}}, {"do": "text.replace", "with": {"find": {"text": "1234"}, "replace": "5678"}}, {"do": "text.rewrite", "with": {"at": "s1/p8", "text": "바라는 효과"}}]}
            say 고쳤습니다.
            """#)
        stage.send("다듬어 줘")
        stage.finish()
        stage.bench.settle()
        let (window, peeker) = (stage.window, stage.window.peeker)
        #expect(window.changes.count == 3 && CommandTable["tools.compare.next"].unavailable(in: window.stateNow) == nil)
        window.perform("tools.compare.next")
        #expect(stage.assistant.opened == window.changes[0].id && peeker.panel?.descendants(PillButton.self).map(\.title) == ["되돌리기", "수락"])
        try Screen.shoot(window.workspace, "판-AI")
        let (spots, texts, at) = (window.changes, stage.bench.session.paragraphs.map(\.text), window.pageView.visibleRect.origin)
        try #require(peeker.panel?.descendants(PillButton.self).last).press()
        #expect(window.changes.count == 2 && !window.changes.contains { $0.id == spots[0].id } && stage.bench.session.paragraphs.map(\.text) == texts)
        #expect(peeker.panel == nil && window.pageView.visibleRect.origin == at && window.window?.firstResponder === window.pageView)
        // 좁은 윈도우에서는 두컴 AI의 판이 본문에 겹쳐 뜬다. 그 판을 덮지 않는다.
        stage.bench.resize(CGSize(width: 640, height: 800))
        if window.state.panels.floats, let assist = window.workspace.assist, let first = window.pageView.reviewMarks.places(in: window.pageView).first {
            peeker.show(first, .hover)
            #expect(peeker.panel.map { $0.frame.maxX <= assist.frame.minX } == true, "\(String(describing: peeker.panel?.frame)) \(assist.frame)")
            // 사이드바까지 열려 본문이 몇십 포인트만 남아도 단추가 다 보인다.
            window.perform("view.sidebar")
            stage.bench.settle()
            if let first = window.pageView.reviewMarks.places(in: window.pageView).first {
                peeker.show(first, .hover)
                #expect(try #require(peeker.panel).descendants(PillButton.self).allSatisfy { $0.frame.width > 30 })
                try Screen.shoot(window.workspace, "판-아주 좁은 본문")
            }
        } else { Issue.record("겹쳐 뜨지 않았다") }
        stage.bench.resize(CGSize(width: 1300, height: 800))
        #expect(peeker.panel == nil)
        // 하나는 되돌린다.
        stage.bench.settle()
        let place = try #require(window.pageView.reviewMarks.places(in: window.pageView).first { $0.id == window.changes[0].id })
        peeker.show(place, .hover)
        try #require(peeker.panel?.descendants(PillButton.self).first).press()
        #expect(window.changes.count == 1 && stage.bench.session.paragraphs.map(\.text) != texts)
    }

    @Test("긴 문서에서 앞에 줄을 넣은 바로 뒤에 카드의 줄을 눌러도 커서는 고친 그 문단에 간다")
    func openingLate() throws {
        let session = try EngineSession(newDocument: "hwpx")
        _ = try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string((1...3000).map { "\($0)째 문단이다" }.joined(separator: "\n"))])])
        let stage = try open(#"""
            call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p20", "text": "여기를 고쳤다"}}]}
            say 고쳤습니다.
            """#, session)
        stage.send("다듬어 줘")
        stage.finish()
        stage.bench.settle()
        let spot = try #require(stage.assistant.report?.spots.first)
        try stage.bench.pick(.caret("s1/p2@0"))
        stage.bench.page.insertText("끼운 줄\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(stage.window.owesReview)
        stage.panel.open(spot)
        let at = try #require(stage.bench.session.place?.caret.components(separatedBy: "@").first)
        #expect(stage.bench.session.paragraphs(from: at, limit: 1).first?.text == "여기를 고쳤다", "\(at)")
    }

    @Test("AI가 답하는 중에 ⎋를 누르면 떠 있던 판만 지고, 한 번 더 눌러야 답이 멈춘다")
    func escapingWhileAnswering() throws {
        let stage = try open(#"""
            call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p8", "text": "바라는 효과"}}]}
            say 고쳤습니다.
            """#)
        stage.send("다듬어 줘")
        stage.finish()
        stage.bench.settle()
        let (window, peeker) = (stage.window, stage.window.peeker)
        peeker.show(try #require(window.pageView.reviewMarks.places(in: window.pageView).first), .hover)
        window.window?.makeFirstResponder(stage.panel.composer.input)
        var stops = 0
        let old = stage.panel.composer.onEscape
        stage.panel.composer.onEscape = { stops += 1 }
        defer { stage.panel.composer.onEscape = old }
        func escape() throws { window.window?.sendEvent(try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.window?.windowNumber ?? 0, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 0x35))) }
        try escape()
        #expect(peeker.panel == nil && stops == 0 && FocusOrder.holds(stage.panel, in: window.window))
        #expect(!peeker.takes(try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 0x35))), "판이 없으면 ⎋는 있던 대로다")
    }

    @Test("표의 칸을 여럿 채워도 고른 곳의 번호가 옆 칸에 있던 글을 가리지 않는다", arguments: ["left", "right"])
    func numbersInTable(align: String) throws {
        // 짝수 칸은 원래 있던 수이고 홀수 칸을 채운다.
        let old = (1...3).map { _ in "\"1,234,567\", \"\", \"1,234,567\", \"\", \"1,234,567\", \"\"" }.map { "[\($0)]" }.joined(separator: ", ")
        let session = try EngineSession(newDocument: "hwpx")
        _ = try session.run([
            EngineOperation("table.create", ["at": "s1/p1", "rows": 3, "columns": 6, "text": try #require(JSONValue(parsing: "[\(old)]"))]),
        ])
        let table = try #require(session.paragraphs(from: "s1/p1", limit: 60).first { $0.at.contains("/t1/r1c1") }?.at.components(separatedBy: "/r1c1").first)
        _ = try session.run([EngineOperation("para.format", ["from": .string("\(table)/r1c1/p1"), "to": .string("\(table)/r3c6/p1"), "set": ["alignment": .string(align)]])])
        let edits = (1...3).flatMap { row in [2, 4, 6].map { #"{"do": "text.insert", "with": {"at": "\#(table)/r\#(row)c\#($0)/p1", "text": "7,654,321"}}"# } }.joined(separator: ", ")
        let stage = try open("call edit {\"ops\": [\(edits)]}\nsay 채웠습니다.", session)
        stage.send("채워 줘")
        stage.finish()
        try Screen.shoot(stage.window.workspace, "assist-table-\(align)")
        let paper = stage.window.pageView
        let badges = try (stage.assistant.report?.spots ?? []).flatMap { spot in
            stage.panel.open(spot)
            stage.bench.settle()
            try Screen.shoot(stage.window.workspace, "assist-table-\(align)-\(spot.number)")
            return paper.reviewMarks.badges.map(\.rect)
        }
        #expect(badges.count == 9)
        // 있던 글의 자리: 칸의 줄에서 정렬한 쪽으로 글의 폭만큼이다.
        var texts: [CGRect] = []
        for column in [1, 3, 5] {
            for row in 1...3 {
                let cell = "\(table)/r\(row)c\(column)/p1"
                texts += stage.bench.session.areas(from: "\(cell)@0", to: "\(cell)@9").map(paper.viewRect)
            }
        }
        #expect(texts.count == 9)
        for badge in badges { #expect(!texts.contains { $0.insetBy(dx: 1, dy: 0).intersects(badge) }, "\(badge)") }
    }

    @Test("일하는 동안 친 글은 그대로고, 손이 쉴 때까지 넣지 않는다")
    func waits() throws {
        let stage = try open(#"""
            call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p8", "text": "기대되는 효과"}}]}
            touch edited
            wait typed
            say 고쳤습니다.
            """#)
        stage.send("다듬어")
        stage.wait("고치지 않는다") { stage.has("edited") }
        try stage.bench.session.select(from: "s1/p5@0", to: "s1/p5@0")
        try stage.bench.session.type("먼저 ", at: 1)
        stage.bench.page.refresh(contentChanged: true)
        let caret = stage.bench.session.place?.from
        stage.window.lastTyped = ProcessInfo.processInfo.systemUptime
        stage.touch("typed")
        // 답을 마쳤어도 방금 쳤으면 기다린다. 그동안 "고쳤습니다"도 보이지 않는다.
        let end = Date(timeIntervalSinceNow: 0.6)
        while Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }
        #expect(stage.assistant.isWorking)
        stage.finish()
        let text = { (at: String) in stage.bench.session.paragraphs(from: at, limit: 1).first?.text ?? "" }
        #expect(text("s1/p5").hasPrefix("먼저 지금까지는") && text("s1/p8") == "기대되는 효과")
        #expect(stage.bench.session.place?.from == caret, "커서는 치던 자리에 있다")
    }

    @Test("답하는 동안 기록에서 지난 때를 보고 있으면 넣지 않고 까닭을 말한다. 돌아오면 넣는다")
    func waitsForReturn() throws {
        let stage = try open(#"""
            call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p8", "text": "기대되는 효과"}}]}
            touch edited
            wait seen
            say 고쳤습니다.
            """#)
        defer { stage.window.assistant?.close() }
        let session = stage.bench.session
        for (index, text) in ["하나 ", "둘 "].enumerated() {
            try session.run([EngineOperation("text.insert", ["at": .string("s1/p\(index + 5)@0"), "text": .string(text)])])
        }
        stage.bench.page.refresh(contentChanged: true)
        stage.send("다듬어")
        stage.wait("고치지 않는다") { stage.has("edited") }
        stage.window.perform("view.history")
        let pane = stage.window.workspace.sidebar.history
        pane.reload()
        // 눌러서 가면 초점은 본문에 있다. 그래도 보고 있는 것이다.
        pane.pick(pane.rows.count - 3)
        #expect(session.state?.canRedo == true && stage.window.isLookingBack)
        stage.touch("seen")
        stage.wait("까닭을 말하지 않는다") { stage.assistant.step?.contains("기록에서 돌아오") == true }
        #expect(session.state?.canRedo == true && stage.assistant.isWorking)
        pane.reload()
        pane.pick(pane.rows.count - 1)
        stage.finish()
        let text = session.paragraphs.map(\.text)
        #expect(text.contains("기대되는 효과") && text.contains { $0.hasPrefix("둘 ") } && session.history.dropped.isEmpty)
        // 답이 끝난 뒤에 지난 때로 가서 새로 부탁한 것은 거기서 하라는 것이다.
        pane.reload()
        pane.pick(0)
        #expect(!stage.window.isLookingBack)
    }

    private final class Asker: NSObject {
        var answer: Bool?
        @objc func document(_ document: NSDocument, shouldClose: Bool, contextInfo: UnsafeMutableRawPointer?) { answer = shouldClose }
    }

    @Test("답하는 중에 닫거나 끝내면 묻고, 그만두기로 한 요청은 다시 묻지 않는다")
    func closing() throws {
        let stage = try open("""
            touch asked
            wait go
            say 고쳤습니다.
            """)
        let document = HancomDocument()
        document.fileType = "한글 문서"
        document.addWindowController(stage.window)
        defer { document.close() }
        var asked = 0
        var drops = false
        let old = HancomDocument.askDropping
        defer { HancomDocument.askDropping = old }
        HancomDocument.askDropping = { _ in
            asked += 1
            return drops
        }
        let asker = Asker()
        let canClose = {
            asker.answer = nil
            document.canClose(withDelegate: asker, shouldClose: #selector(Asker.document(_:shouldClose:contextInfo:)), contextInfo: nil)
            return asker.answer
        }
        #expect(canClose() == true && asked == 0)
        stage.send("다듬어")
        stage.wait("일하지 않는다") { stage.has("asked") }
        #expect(canClose() == false && document.waitsForAssistant() && asked == 2 && stage.assistant.isWorking)
        drops = true
        #expect(canClose() == true && !document.waitsForAssistant() && asked == 3)
        // 다른 문서에서 끝내기를 그만뒀으면 다음에 다시 묻는다.
        NSDocumentController.shared.addDocument(document)
        HancomDocument.keepRequests()
        NSDocumentController.shared.removeDocument(document)
        #expect(canClose() == true && asked == 4)
        stage.touch("go")
        stage.finish()
        #expect(canClose() == true && asked == 4)
    }

    @Test("멈추면 문서는 그대로고, 막히면 까닭과 할 일을 말한다")
    func stops() throws {
        let stage = try open("touch started\nwait never\n---\ndie Error: please run /login")
        let recorded = stage.bench.session.recorded
        stage.send("해 줘")
        stage.wait("시작하지 않는다") { stage.has("started") }
        #expect(stage.panel.composer.descendant(SendButton.self)?.isWorking == true)
        stage.panel.composer.onEscape()
        stage.finish()
        #expect(stage.assistant.turns.last?.state == .stopped && stage.bench.session.recorded == recorded)
        stage.touch("never")
        stage.send("다시")
        stage.finish()
        guard case .failed(let own)? = stage.assistant.turns.last?.state else { return #expect(Bool(false), "\(stage.assistant.turns)") }
        #expect(own.remedy == .checkLogin(command: "claude login") && own.told.contains("로그아웃되었습니다"))
        try Screen.shoot(stage.window.workspace, "assist-trouble")
    }

    @Test("고른 글만 고치게 하고, 조각을 떼면 문서 전체, 또 떼면 문서 없이다")
    func narrows() throws {
        let stage = try open("say 네\n---\nsay 네\n---\nsay 네")
        try stage.bench.session.select(from: "s1/p3@0", to: "s1/p5@3")
        stage.bench.page.refresh()
        stage.bench.settle()
        #expect(stage.assistant.sight == .chosen(paragraphs: ["s1/p3", "s1/p4", "s1/p5"]))
        try Screen.shoot(stage.window.workspace, "assist-ask")
        stage.send("하나")
        stage.finish()
        stage.assistant.dropSight()
        #expect(stage.assistant.sight == .document)
        stage.assistant.dropSight()
        #expect(stage.assistant.sight == .nothing)
        stage.send("둘")
        stage.finish()
        let asks = stage.read("asks").split(separator: "\n")
        try #require(asks.count == 2, "\(asks)")
        #expect(asks[0].contains("이 문단들만 고칠 수 있다") && asks[1].contains("문서를 보지 않고 답한다"))
    }

    @Test("보고 있는 문서는 이름과 Finder의 아이콘으로 말한다")
    func namesDocument() throws {
        let stage = try open("say 네")
        let titles = { stage.panel.composer.descendants(Chip.self).map { $0.accessibilityLabel() ?? "" } }
        let file = stage.folder.appending(path: "2026년 사업 추진 계획(안) 최종 수정본 회람용 배포본.hwpx")
        try Data().write(to: file)
        let document = NSDocument()
        document.fileURL = file
        document.addWindowController(stage.window)
        defer { document.close() }
        stage.panel.update()
        #expect(titles().contains(file.lastPathComponent), "\(titles())")
        let mark = FileMark.painter(file, name: file.lastPathComponent)(false)
        #expect(mark?.isValid == true && mark?.tiffRepresentation != FileMark.painter(nil, name: "가.pdf")(false)?.tiffRepresentation)
        try Screen.shoot(stage.window.workspace, "assist-named")
        #expect(Screen.faults(in: stage.panel).isEmpty, "\(Screen.faults(in: stage.panel))")
    }

    /// 색이 다른 그림 파일 하나
    private func picture(_ name: String, in folder: URL, _ hue: CGFloat) throws -> URL {
        let own = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 120, pixelsHigh: 80, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: own)
        NSColor(hue: hue, saturation: 0.7, brightness: 0.9, alpha: 1).setFill()
        CGRect(x: 0, y: 0, width: 120, height: 80).fill()
        NSGraphicsContext.restoreGraphicsState()
        let url = folder.appending(path: name)
        try own.representation(using: .png, properties: [:])?.write(to: url)
        return url
    }

    @Test("붙인 것이 많으면 두 줄까지 보이고 나머지는 수로 말한다. 누르면 크게 보이고, 보낸 뒤에도 볼 수 있다")
    func attaches() async throws {
        let (preview, popUp) = (Previewer.open, DocumentWindowController.popUp)
        defer { (Previewer.open, DocumentWindowController.popUp) = (preview, popUp) }
        var seen: (files: [String], index: Int)?
        Previewer.open = { files, index in seen = (files.map(\.lastPathComponent), index) }
        var menu: NSMenu?
        DocumentWindowController.popUp = { own, _, _ in menu = own }
        let stage = try open("say 네")
        let files = try (1...8).map { try picture("현장 사진 \($0)번.png", in: stage.folder, CGFloat($0) / 9) }
        stage.panel.attach(files)
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 8 }
        stage.bench.settle()
        let holder = try #require(stage.panel.composer.descendant(Wrapping.self))
        let shown = { holder.descendants(Chip.self).filter { !$0.isHidden } }
        let more = try #require(shown().last)
        let hidden = 8 - (shown().count - 2)
        #expect(stage.assistant.attached.map(\.name) == files.map(\.lastPathComponent), "고른 차례대로")
        #expect(more.accessibilityLabel() == "외 \(hidden)개" && Set(shown().map(\.frame.minY)).count == 2 && more.toolTip?.contains("현장 사진 8번.png") == true, "\(shown().map { $0.accessibilityLabel() ?? "" })")
        try Screen.shoot(stage.window.workspace, "assist-attached")
        #expect(Screen.faults(in: stage.panel).isEmpty, "\(Screen.faults(in: stage.panel))")
        _ = more.accessibilityPerformPress()
        #expect(menu?.items.count == hidden && menu?.items.last?.submenu?.items.map(\.title) == ["확대하여 보기", "제거"])
        let first = try #require(shown().first { $0.accessibilityLabel()?.hasPrefix("현장 사진") == true })
        _ = first.accessibilityPerformPress()
        #expect(seen?.files.count == 8 && seen?.index == stage.assistant.attached.firstIndex { $0.name == first.accessibilityLabel() })
        // Tab으로 칩과 그 안의 ×에 닿는다.
        #expect(first.nextKeyView is CloseMark)
        // 뗀 만큼 숨었던 것이 나온다.
        for own in stage.assistant.attached.prefix(6) { stage.assistant.detach(own.id) }
        stage.bench.settle()
        #expect(!shown().contains { $0.accessibilityLabel()?.hasPrefix("외 ") == true })
        stage.send("보고 말해 줘")
        stage.finish()
        let sent = try #require(stage.panel.descendants(TurnView.self).last?.descendants(Chip.self).first)
        seen = nil
        _ = sent.accessibilityPerformPress()
        // 아직 이 대화에 있는 것이라 조각이 메뉴를 편다. 그 첫 줄이 크게 보기다.
        let item = try #require(menu?.items.first { $0.title == "확대하여 보기" })
        _ = item.target?.perform(item.action, with: item)
        #expect(seen?.files.count == 1)
    }

    @Test("스크롤 막대를 늘 보이는 Mac에서도 글의 길이와 상관없이 칸의 높이가 한 번에 정해진다")
    func growsOnce() throws {
        let stage = try open("say 네")
        let input = stage.panel.composer.input
        let scroll = try #require(input.enclosingScrollView)
        scroll.scrollerStyle = .legacy
        let full = scroll.frame.width
        for count in Array(1...40) + Array(stride(from: 45, through: 140, by: 5)) {
            stage.panel.composer.text = String(repeating: "가 나", count: count)
            stage.bench.settle()
            // 막대가 폭을 차지하면 줄이 늘고, 늘어난 높이에 막대가 사라지면 다시 줄어 끝나지 않는다. 앱이 그대로 죽었다.
            let isTall = scroll.frame.height >= 150
            #expect(scroll.hasVerticalScroller == isTall, "\(count)")
            if !isTall { #expect(input.frame.width == full, "\(count)") }
        }
        #expect(scroll.frame.height == 150)
        stage.panel.composer.text = "가"
        stage.bench.settle()
        #expect(scroll.frame.height < 30 && !scroll.hasVerticalScroller)
    }

    @Test("그림이나 파일을 복사했으면 입력칸에서 붙이기를 고를 수 있다")
    func validatesPaste() throws {
        let stage = try open("say 네")
        let input = stage.panel.composer.input
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally(); Composer.Input.board = .general }
        Composer.Input.board = board
        let item = NSMenuItem(title: "붙이기", action: #selector(NSText.paste(_:)), keyEquivalent: "")
        board.setData(try Data(contentsOf: picture("찍은 것.png", in: stage.folder, 0.3)), forType: .png)
        #expect(input.validateMenuItem(item) && input.validateUserInterfaceItem(item))
        board.clearContents()
        board.writeObjects([stage.folder as NSURL])
        #expect(input.validateMenuItem(item))
    }

    @Test("전에 고른 AI가 있으면 찾는 동안에도 바로 적을 수 있고, 찾은 뒤에 보낼 수 있다")
    func writesWhileLooking() async throws {
        let stage = try open("say 네", looksSlowly: true)
        #expect(!stage.panel.composer.isHidden && stage.window.window?.firstResponder === stage.panel.composer.input)
        stage.panel.composer.text = "먼저 적은 글"
        #expect(stage.assistant.agent == nil, "아직 찾는 중이다")
        try await stage.yield("찾지 못한다") { stage.assistant.agent != nil }
        stage.bench.settle()
        #expect(stage.panel.composer.text == "먼저 적은 글" && stage.window.window?.firstResponder === stage.panel.composer.input)
    }

    @Test("화면을 찍어 클립보드에 담은 그림을 붙여 넣는다. 긴 글은 칸이 여덟 줄까지 자라고 그 안에서 굴린다")
    func pastes() async throws {
        let stage = try open("say 네")
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        board.setData(try Data(contentsOf: picture("찍은 것.png", in: stage.folder, 0.3)), forType: .png)
        let data = try #require(AttachmentReader.picture(on: board))
        stage.panel.composer.onPicture(data)
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 1 }
        stage.panel.composer.onPicture(data)
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 2 }
        // 하나를 떼고 빠르게 둘을 더 붙여도 남은 것을 밀어내지 않는다.
        stage.assistant.detach(stage.assistant.attached[0].id)
        stage.panel.composer.onPicture(data)
        stage.panel.composer.onPicture(data)
        #expect(stage.assistant.reading.count == 2 && !stage.assistant.send("아직"), "다 읽기 전에 보내면 자료 없이 간다")
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 3 && stage.assistant.reading.isEmpty }
        #expect(stage.assistant.attached.map(\.name) == ["붙여넣은 이미지 #2.png", "붙여넣은 이미지 #3.png", "붙여넣은 이미지 #4.png"])
        // 글이 함께 있으면(표를 복사한 것) 글이다.
        board.clearContents()
        board.setString("글", forType: .string)
        board.setData(data, forType: .png)
        #expect(AttachmentReader.picture(on: board) == nil)
        let input = stage.panel.composer.input
        let height = { input.enclosingScrollView?.frame.height ?? 0 }
        stage.bench.settle()
        let low = height()
        stage.panel.composer.text = "한 줄\n두 줄\n세 줄"
        stage.bench.settle()
        let some = height()
        stage.panel.composer.text = (1...40).map { "\($0)번째 줄에 적은 긴 요청의 글입니다." }.joined(separator: "\n")
        stage.bench.settle()
        #expect(low < some && some < height() && height() == 150 && input.frame.height > 400, "\(low) \(some) \(height())")
        try Screen.shoot(stage.window.workspace, "assist-long")
        #expect(Screen.faults(in: stage.panel).isEmpty, "\(Screen.faults(in: stage.panel))")
    }

    @Test("암호가 걸린 문서는 보내기 전에 한 번 묻고, 보내지 않으면 적은 글이 남는다")
    func asks() throws {
        let stage = try open("say 네\n---\nsay 네")
        try stage.bench.session.setPassword(["k", "7", "x"].joined())
        stage.send("요약해 줘")
        #expect(!stage.assistant.isWorking && stage.assistant.turns.isEmpty && stage.assistant.asking == "요약해 줘")
        #expect(stage.window.window?.firstResponder is PillButton && (stage.window.window?.firstResponder as? PillButton)?.title == "보내지 않음")
        try Screen.shoot(stage.window.workspace, "assist-lock")
        #expect(Screen.faults(in: stage.panel).isEmpty, "\(Screen.faults(in: stage.panel))")
        stage.panel.cancelOperation(nil)
        #expect(stage.panel.composer.text == "요약해 줘" && stage.assistant.asking == nil && stage.read("asks").isEmpty)
        stage.panel.composer.onSend("요약해 줘")
        try #require(stage.panel.descendants(PillButton.self).first { $0.title == "보내기" }).press()
        stage.finish()
        #expect(stage.assistant.turns.last?.state == .done)
        // 이 창에서는 다시 묻지 않는다.
        stage.send("또")
        #expect(stage.assistant.asking == nil)
        stage.finish()
        #expect(stage.read("asks").split(separator: "\n").count == 2)
    }

    @Test("판을 닫아도 하던 일은 이어지고, 상태줄과 단추의 점이 알린다")
    func goesOn() throws {
        let stage = try open("wait go\n" + Self.edits)
        stage.send("다듬어 줘")
        stage.window.perform("view.assist")
        stage.bench.settle()
        let shown = { stage.window.workspace.status.descendants(ToolButton.self).map(\.title) }
        #expect(stage.panel.isHidden && shown().contains("두컴 AI가 일하는 중"), "\(shown())")
        stage.touch("go")
        stage.finish()
        stage.bench.settle()
        #expect(stage.assistant.hasNews && shown().contains("확인할 곳 4"), "\(shown())")
        // 누르면 판이 열리고 첫 곳이 펼쳐진다.
        stage.window.workspace.status.onAssist()
        stage.bench.settle()
        #expect(!stage.panel.isHidden && !stage.assistant.hasNews && stage.assistant.opened == stage.assistant.report?.spots.first?.id)
        #expect(shown().contains("확인할 곳 4"))
        stage.assistant.accept(nil)
        stage.bench.settle()
        #expect(!shown().contains { $0.hasPrefix("확인할 곳") })
    }

    @Test("나눈 말을 남기고, 다시 열어 이어 가면 AI가 앞의 말을 안다. 지우면 남긴 것까지 지운다")
    func resumes() throws {
        let stage = try open("say 결론은 [s1/p5]입니다\n---\nsay 네\n---\nsay 이어서")
        let records = AssistCenter.shared.records
        let file = stage.folder.appending(path: "보고서.hwpx")
        // 저장한 적 없는 문서의 것은 처음 저장할 때 남는다.
        stage.send("요약해 줘")
        stage.finish()
        #expect(records.isEmpty)
        let document = NSDocument()
        document.fileURL = file
        document.addWindowController(stage.window)
        defer { document.close() }
        stage.assistant.keep()
        #expect(records.of(file).map(\.title) == ["요약해 줘"] && records.of(file)[0].turns[0].answer == "결론은 1쪽입니다")
        #expect(stage.assistant.past.isEmpty, "지금 하는 대화는 지난 것이 아니다")
        stage.assistant.startOver()
        stage.send("다른 이야기")
        stage.finish()
        #expect(records.of(file).count == 2)
        let old = try #require(stage.assistant.past.first)
        // 목록에서 고른다. 대화는 그 아래 그대로다.
        let own = try browse(stage)
        #expect(own.list.shown.map(\.title) == ["요약해 줘"] && !stage.panel.composer.isHidden)
        own.press(.carriageReturn)
        #expect(stage.assistant.turns.map(\.ask) == ["요약해 줘"] && !stage.panel.composer.isHidden)
        stage.send("더 짧게")
        stage.finish()
        #expect(stage.read("asks").split(separator: "\n").last?.contains("결론은 1쪽입니다") == true)
        #expect(records.of(file).first { $0.id == old.id }?.turns.map(\.ask) == ["요약해 줘", "더 짧게"])
        stage.assistant.erase()
        #expect(stage.assistant.turns.isEmpty && records.of(file).map(\.title) == ["다른 이야기"])
        // 끄면 새로 남기지 않는다.
        stage.window.preferences.assistKeeps = false
        stage.assistant.keep()
        #expect(records.of(file).count == 1)
    }

    /// 지난 대화의 목록을 띄운다. 작은 창 대신 화면에 없는 창에 놓는다.
    @MainActor
    private struct Browsing {
        let list: RecordList
        let window: NSWindow
        let popover: NSPopover

        enum Key: UInt16 { case carriageReturn = 0x24, down = 0x7D, up = 0x7E, escape = 0x35 }
        /// 찾는 칸에서 누른 글쇠
        func press(_ key: Key) {
            let selector = switch key {
            case .carriageReturn: #selector(NSResponder.insertNewline(_:))
            case .down: #selector(NSResponder.moveDown(_:))
            case .up: #selector(NSResponder.moveUp(_:))
            case .escape: #selector(NSResponder.cancelOperation(_:))
            }
            _ = list.descendants(TextBox.self).first?.onKey?(selector)
        }
        func type(_ text: String) {
            guard let box = list.descendants(TextBox.self).first else { return }
            box.input.stringValue = text
            box.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
        }
        /// 목록에 초점을 두고 ⌫
        func delete() throws {
            let table = try #require(list.descendants(NSTableView.self).first)
            window.makeFirstResponder(table)
            table.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: "\u{7F}", charactersIgnoringModifiers: "\u{7F}", isARepeat: false, keyCode: 0x33)))
        }
        var note: String { list.descendants(Label.self).filter { !$0.isHiddenOrHasHiddenAncestor }.map(\.stringValue).joined(separator: " | ") }
    }

    private func browse(_ stage: Stage) throws -> Browsing {
        let pop = AssistPanel.pop
        defer { AssistPanel.pop = pop }
        // 띄운 적 없는 창은 닫혀도 알리지 않는다.
        stage.panel.popoverDidClose(Notification(name: NSPopover.didCloseNotification))
        var shown: Browsing?
        AssistPanel.pop = { popover, _ in
            guard let list = popover.contentViewController?.view as? RecordList else { return }
            let window = NSWindow(contentRect: CGRect(origin: .zero, size: list.fittingSize), styleMask: [.borderless], backing: .buffered, defer: true)
            window.contentView = list
            window.isReleasedWhenClosed = false
            shown = Browsing(list: list, window: window, popover: popover)
        }
        let button = try #require(stage.panel.descendants(ToolButton.self).first { $0.title == "지난 대화" })
        #expect(button.isEnabled)
        button.press()
        return try #require(shown)
    }

    /// 보관한 대화 하나. `file`이 없으면 이 창의 문서 것이다.
    private func keep(_ ask: String, in file: URL, _ answer: String = "답", minutes: Double = 0, count: Int = 1) throws {
        let turns = (0..<count).map { AssistRecord.Turn(ask: $0 == 0 ? ask : "\(ask) \($0 + 1)", answer: answer) }
        try AssistCenter.shared.records.put(AssistRecord(file: AssistRecords.path(file), changed: .now.addingTimeInterval(-minutes * 60), turns: turns))
    }

    /// 파일이 있는 문서의 창
    private func document(_ stage: Stage, _ name: String = "가.hwpx") throws -> (document: NSDocument, file: URL) {
        let file = stage.folder.appending(path: name)
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: file)
        let document = NSDocument()
        document.fileURL = file
        document.addWindowController(stage.window)
        return (document, file)
    }

    @Test("보내지 못해 돌아온 자료를 떼고 다시 하면, 뗀 것은 가지 않는다")
    func detachedThenAgain() async throws {
        let stage = try open("say 네")
        let file = stage.folder.appending(path: "메모.txt")
        try "뗄 메모".write(to: file, atomically: true, encoding: .utf8)
        stage.panel.attach([file])
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 1 }
        // AI가 일할 폴더를 만들 수 없어 엔진이 받지 않는다.
        let place = stage.folder.appending(path: "ai")
        try? FileManager.default.removeItem(at: place)
        try Data().write(to: place)
        stage.send("봐")
        #expect(stage.assistant.attached.count == 1 && !stage.assistant.isWorking, "\(stage.assistant.turns)")
        for own in stage.assistant.attached { stage.assistant.detach(own.id) }
        try FileManager.default.removeItem(at: place)
        stage.assistant.again()
        stage.finish()
        let asks = stage.read("asks")
        #expect(!asks.isEmpty && !asks.contains("메모"), "\(asks.prefix(600))")
    }

    @Test("지난 대화의 모습. 0, 1, 3, 200개와 아주 긴 제목이 넘치지 않고, 띄우는 데 오래 걸리지 않는다")
    func pastLooks() throws {
        for count in [0, 1, 3, 200] {
            let stage = try open("say 네")
            let (document, file) = try document(stage)
            defer { document.close() }
            let other = stage.folder.appending(path: "2026년 상반기 부서별 사업 추진 실적 보고(최종 수정본).hwpx")
            try keep("다른 문서의 대화", in: other, "예산은 130억 원입니다")
            for index in 0..<min(count, 199) { try keep(index == 0 ? "이 문서의 3쪽부터 7쪽까지 표를 모두 찾아서 숫자가 본문과 맞는지 하나씩 견주어 보고 틀린 것만 알려 줘" : "요청 \(index)", in: file, "예산을 봤습니다", minutes: Double(index * 700)) }
            stage.panel.update()
            let start = Date.now
            let own = try browse(stage)
            let spent = Date.now.timeIntervalSince(start)
            #expect(spent < 0.3, "시험은 최적화하지 않은 코드다: \(spent)")
            #expect(own.list.shown.count == min(count, 199))
            for (look, appearance) in Screen.appearances {
                own.window.appearance = NSAppearance(named: appearance)
                own.window.backgroundColor = Palette.sheet
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
                #expect(own.list.frame.width == AssistPanel.width - 20)
                try Screen.shoot(own.list, "지난 대화-\(count)-\(look)")
                own.type("예산")
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
                try Screen.shoot(own.list, "지난 대화-\(count)-찾기-\(look)")
                own.type("")
            }
            own.press(.escape)
        }
        #expect(AssistPanel.width > 0)
    }

    @Test("이 문서에 지난 대화가 없어도 다른 문서의 것을 찾아 그 문서에서 연다. 파일이 없으면 말하고 대화는 둔다")
    func elsewhere() throws {
        let stage = try open("say 네")
        let (document, _) = try document(stage)
        defer { document.close() }
        #expect(stage.panel.descendants(ToolButton.self).first { $0.title == "지난 대화" }?.isEnabled == false)
        let (there, gone) = (stage.folder.appending(path: "나.hwpx"), stage.folder.appending(path: "없는 것.hwpx"))
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: there)
        try keep("표를 고쳐 줘", in: there, "예산은 130억 원으로 바꿨습니다")
        try keep("없는 문서", in: gone, "예산을 물었습니다", minutes: 5)
        var went: [String] = []
        stage.panel.onElsewhere = { went.append("\($0.title) \($1.lastPathComponent)") }
        let own = try browse(stage)
        #expect(own.list.shown.isEmpty && own.note.contains("다른 문서의 대화는 찾아서 엽니다"))
        own.type("예산")
        #expect(own.list.shown.map(\.title) == ["다른 문서", "표를 고쳐 줘", "없는 문서"])
        #expect(own.list.shown[1].detail == "나.hwpx · 예산은 130억 원으로 바꿨습니다", "제목이 아니라 답에서 찾았으면 그 글을 보인다")
        // 머리는 고르지 않는다.
        own.press(.up)
        own.press(.down)
        own.press(.carriageReturn)
        #expect(went.isEmpty && own.note.contains("문서를 찾을 수 없습니다") && AssistCenter.shared.records.count == 2)
        own.press(.up)
        own.press(.carriageReturn)
        #expect(went == ["표를 고쳐 줘 나.hwpx"] && stage.assistant.turns.isEmpty, "이 창의 대화는 그대로다")
    }

    @Test("보관하지 않은 말이 있으면 옮기기 전에 묻고, 취소하면 그대로다. 답하는 중이면 볼 수만 있다")
    func losing() throws {
        let stage = try open("say 하나\n---\nwait go\nsay 둘")
        let (document, file) = try document(stage)
        defer { document.close() }
        try keep("앞의 것", in: file)
        let ask = AssistPanel.askLosing
        defer { AssistPanel.askLosing = ask }
        var (asked, goes) = (0, false)
        AssistPanel.askLosing = {
            asked += 1
            return goes
        }
        stage.window.preferences.assistKeeps = false
        stage.send("남지 않을 말")
        stage.finish()
        try browse(stage).press(.carriageReturn)
        #expect(asked == 1 && stage.assistant.turns.map(\.ask) == ["남지 않을 말"])
        stage.send("기다리는 말")
        let own = try browse(stage)
        own.press(.carriageReturn)
        #expect(asked == 1 && stage.assistant.turns.count == 2 && own.note.contains("답이 끝난 후"))
        stage.touch("go")
        stage.finish()
        #expect(!own.note.contains("답이 끝난 후"), "이제 열 수 있다")
        goes = true
        try browse(stage).press(.carriageReturn)
        #expect(asked == 2 && stage.assistant.turns.map(\.ask) == ["앞의 것"])
        // 남긴 말만 있으면 묻지 않는다.
        stage.window.preferences.assistKeeps = true
        try keep("또 하나", in: file, minutes: -5)
        try browse(stage).press(.carriageReturn)
        #expect(asked == 2 && stage.assistant.turns.map(\.ask) == ["또 하나"])
        // 남긴 것을 설정에서 모두 지웠으면 화면에만 있다. 옮기기 전에 묻는다.
        let before = asked
        AssistCenter.shared.records.removeAll()
        try keep("그 뒤의 것", in: file)
        goes = false
        try browse(stage).press(.carriageReturn)
        #expect(asked == before + 1 && !stage.assistant.turns.contains { $0.ask == "그 뒤의 것" })
    }

    @Test("지워도 목록은 열려 있고 고른 자리가 이어진다. 마지막 것을 지우면 찾는 칸으로 가고, 지우지 못하면 남는다")
    func deletes() throws {
        let stage = try open("say 네")
        let (document, file) = try document(stage)
        defer { document.close() }
        for (index, name) in ["하나", "둘", "셋"].enumerated() { try keep(name, in: file, minutes: Double(index)) }
        let own = try browse(stage)
        own.press(.down)
        try own.delete()
        #expect(own.list.shown.map(\.title) == ["하나", "셋"])
        // 떠 있는 동안 새 대화가 맨 위에 와도 고른 대화가 바뀌지 않는다.
        try keep("새것", in: file, minutes: -1)
        stage.panel.update()
        try own.delete()
        #expect(own.list.shown.map(\.title) == ["새것", "하나"])
        // 잠근 파일은 지우지 못한다.
        let kept = try #require(FileManager.default.enumerator(at: stage.folder, includingPropertiesForKeys: nil)?.compactMap { $0 as? URL }.filter { $0.pathExtension == "json" && UUID(uuidString: $0.deletingPathExtension().lastPathComponent) != nil })
        func lock(_ isOn: Bool) throws { for file in kept { try FileManager.default.setAttributes([.immutable: isOn], ofItemAtPath: file.path) } }
        try lock(true)
        try own.delete()
        try lock(false)
        #expect(own.list.shown.count == 2 && own.note.contains("삭제할 수 없습니다"))
        // 줄의 지우기 단추에 초점이 있었으면 이어 받은 줄로 간다.
        let table = try #require(own.list.descendants(NSTableView.self).first)
        let bin = try #require(table.view(atColumn: 0, row: table.selectedRow, makeIfNecessary: true)?.descendants(CloseMark.self).first)
        #expect(own.window.makeFirstResponder(bin) && own.window.firstResponder === bin)
        _ = bin.accessibilityPerformPress()
        #expect(own.list.shown.count == 1 && own.window.firstResponder === table)
        try own.delete()
        #expect(own.list.shown.isEmpty && own.window.firstResponder !== own.list.descendants(NSTableView.self).first)
        let button = try #require(stage.panel.descendants(ToolButton.self).first { $0.title == "지난 대화" })
        #expect(button.isEnabled, "떠 있는 동안에는 흐려지지 않는다")
        stage.panel.popoverDidClose(Notification(name: NSPopover.didCloseNotification))
        #expect(!button.isEnabled && button.toolTip == "보관한 지난 대화가 없습니다")
    }

    @Test("빈 대화에는 가장 최근 것을 잇는 줄이 있고, 새 대화로 비운 때만 없다. 열 번보다 앞의 말은 AI에게 가지 않는다고 말한다")
    func rejoins() throws {
        let stage = try open("say 네\n---\nsay 네\n---\nsay 네")
        let (document, file) = try document(stage)
        defer { document.close() }
        try keep("긴 대화", in: file, "긴 답", count: 12)
        try keep("더 오래된 것", in: file, minutes: 90)
        stage.panel.update()
        func row() -> IdeaRow? { stage.panel.descendants(IdeaRow.self).first { !$0.isHiddenOrHasHiddenAncestor && $0.accessibilityLabel()?.hasPrefix("긴 대화, ") == true } }
        try Screen.shoot(stage.window.workspace, "지난 대화-이어가기")
        #expect(Screen.faults(in: stage.panel).isEmpty, "\(Screen.faults(in: stage.panel))")
        _ = try #require(row()).accessibilityPerformPress()
        #expect(stage.assistant.turns.count == 12 && row() == nil)
        func told() -> Bool { stage.panel.descendants(Label.self).contains { !$0.isHiddenOrHasHiddenAncestor && $0.stringValue.contains("최근 10번만") } }
        #expect(told())
        // 엔진이 전하는 수와 화면이 말하는 수가 같다.
        stage.send("이어서")
        stage.finish()
        let sent = stage.read("asks")
        #expect(sent.contains("긴 대화 3") && !sent.contains("긴 대화 2\\n") && sent.contains("긴 대화 12"), "\(sent.prefix(900))")
        stage.panel.descendants(ToolButton.self).first { $0.title == "새 대화" }?.press()
        #expect(stage.assistant.turns.isEmpty && row() == nil, "방금 떠난 대화로 돌아가라고 하지 않는다")
        stage.send("새 이야기")
        stage.finish()
        stage.assistant.erase()
        #expect(row() != nil, "지운 뒤에는 다시 권한다")
        #expect(!told())
    }

    @Test("이름을 바꿔도 대화는 하나이고, 지운 것과 보관을 꺼 둔 동안의 말은 나중에도 남기지 않는다")
    func keepsOnce() throws {
        let stage = try open("say 하나\n---\nsay 둘\n---\nsay 셋\n---\nsay 넷\n---\nsay 다섯\n---\nwait go\nsay 여섯")
        let records = AssistCenter.shared.records
        let (old, new) = (stage.folder.appending(path: "가.hwpx"), stage.folder.appending(path: "나.hwpx"))
        let document = NSDocument()
        document.fileURL = old
        document.addWindowController(stage.window)
        defer { document.close() }
        stage.send("하나")
        stage.finish()
        records.move(from: old, to: new)
        document.fileURL = new
        stage.send("둘")
        stage.finish()
        #expect(records.of(new).map { $0.turns.map(\.ask) } == [["하나", "둘"]] && records.of(old).isEmpty)
        // 설정에서 모두 지운 뒤의 답에 앞의 말이 딸려 오지 않는다.
        records.removeAll()
        stage.send("셋")
        stage.finish()
        #expect(records.of(new).map { $0.turns.map(\.ask) } == [["셋"]])
        stage.window.preferences.assistKeeps = false
        stage.send("넷")
        stage.finish()
        stage.window.preferences.assistKeeps = true
        stage.assistant.keep()
        #expect(records.of(new).map { $0.turns.map(\.ask) } == [["셋"]], "꺼 둔 동안의 말은 남지 않는다")
        // 다시 켠 뒤의 말은 앞에 남긴 것에 이어지고, 앞의 것을 덮지 않는다.
        stage.send("다섯")
        stage.finish()
        #expect(records.of(new).map { $0.turns.map(\.ask) } == [["셋", "다섯"]])
        // 답을 기다리는 동안 껐다 켠 것도 꺼 둔 동안의 말이다.
        stage.send("여섯")
        stage.window.preferences.assistKeeps = false
        stage.window.preferences.assistKeeps = true
        stage.touch("go")
        stage.finish()
        #expect(records.of(new).map { $0.turns.map(\.ask) } == [["셋", "다섯"]])
        #expect(stage.assistant.turns.count == 6, "화면에는 그대로 있다")
    }

    @Test("보관을 끄고 다시 해도, 이미 남긴 요청은 지난 대화에 남는다")
    func retriesPrivately() throws {
        let stage = try open("die 안 됨")
        let records = AssistCenter.shared.records
        let document = NSDocument()
        document.fileURL = stage.folder.appending(path: "가.hwpx")
        document.addWindowController(stage.window)
        defer { document.close() }
        stage.send("첫 요청")
        stage.finish()
        let asks = { records.of(document.fileURL!).flatMap { $0.turns.map(\.ask) } }
        #expect(asks() == ["첫 요청"])
        stage.window.preferences.assistKeeps = false
        stage.assistant.again()
        stage.finish()
        stage.window.preferences.assistKeeps = true
        stage.send("다음 요청")
        stage.finish()
        #expect(asks() == ["첫 요청", "다음 요청"])
    }

    @Test("저장한 적 없는 문서에서 모두 지운 뒤 처음 저장해도 그 앞의 말은 남지 않는다")
    func clearsUnsaved() throws {
        let stage = try open("say 하나\n---\nsay 둘")
        stage.send("하나")
        stage.finish()
        let records = AssistCenter.shared.records
        records.removeAll()
        stage.send("둘")
        stage.finish()
        let document = NSDocument()
        document.fileURL = stage.folder.appending(path: "가.hwpx")
        document.addWindowController(stage.window)
        defer { document.close() }
        stage.assistant.keep()
        #expect(records.of(document.fileURL!).map { $0.turns.map(\.ask) } == [["둘"]])
    }

    @Test("보관한 답의 쪽 번호는 그 뒤에 문단이 없어져도 그대로다")
    func keepsPages() throws {
        let stage = try open("say 둘([s1/p5]~[s1/p8])을 봤습니다.\n---\nsay 네")
        let document = NSDocument()
        document.fileURL = stage.folder.appending(path: "가.hwpx")
        document.addWindowController(stage.window)
        defer { document.close() }
        stage.send("하나")
        stage.finish()
        let answers = { AssistCenter.shared.records.of(document.fileURL!).flatMap { $0.turns.map(\.answer) } }
        #expect(answers() == ["둘(1쪽~1쪽)을 봤습니다."])
        _ = try stage.bench.session.run([EngineOperation("para.delete", ["from": "s1/p8", "to": "s1/p8"])])
        stage.send("둘")
        stage.finish()
        #expect(answers().first == "둘(1쪽~1쪽)을 봤습니다." && answers().count == 2)
    }

    @Test("남은 곳의 카드는 새 요청을 하는 동안에도 있고, 낮은 창에서 접힌 할 일에는 초점이 가지 않는다")
    func keepsLeftover() throws {
        // 새 대화는 프로세스도 새것이라 대본을 처음부터 다시 읽는다.
        let stage = try open("wait go\n" + #"call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p8", "text": "효과"}}]}"# + "\nsay 네", size: CGSize(width: 640, height: 420))
        stage.touch("go")
        stage.send("하나")
        stage.finish()
        try FileManager.default.removeItem(at: stage.folder.appending(path: "go"))
        stage.assistant.startOver()
        stage.send("둘")
        stage.bench.settle()
        #expect(stage.assistant.isWorking && stage.panel.descendants(ChangeCard.self).contains { !$0.isHiddenOrHasHiddenAncestor })
        stage.touch("go")
        stage.finish()
        #expect(stage.assistant.turns.map(\.ask) == ["둘"] && stage.panel.descendants(ChangeCard.self).filter { !$0.isHiddenOrHasHiddenAncestor }.count == 1)
        stage.assistant.accept(nil)
        stage.assistant.startOver()
        stage.bench.settle()
        _ = stage.panel.composer.onUp()
        let row = try #require(stage.window.window?.firstResponder as? IdeaRow)
        #expect(!row.isHiddenOrHasHiddenAncestor)
    }

    @Test("켜지 않으면 단추도 판도 없고, 처음 켜면 어느 AI인지 먼저 고른다")
    func starts() throws {
        let plain = Bench(try Report.make())
        #expect(plain.window.workspace.assist == nil && plain.window.assistant == nil)
        #expect(plain.window.window?.toolbar?.items.contains { $0.itemIdentifier.rawValue == "view.assist" } == false)
        let stage = try open("say 네", isReady: false)
        #expect(stage.panel.composer.isHidden)
        try Screen.shoot(stage.window.workspace, "assist-setup")
        let use = try #require(stage.panel.descendants(PillButton.self).first { $0.title == "사용" })
        use.press()
        #expect(!stage.panel.composer.isHidden && stage.window.preferences.assistAgent == "claude")
        // 끄면 모두 사라진다.
        stage.window.preferences.assistIsOn = false
        NotificationCenter.default.post(name: Preferences.changed, object: stage.window.preferences)
        #expect(stage.window.workspace.assist == nil && stage.window.assistant == nil && !stage.window.state.panels.assist)
    }

    @Test("설정의 두컴 AI 장은 셋을 같은 꼴로 보이고 넘치지 않는다")
    func settings() throws {
        let stage = try open("say 네", isReady: false)
        let preferences = stage.window.preferences
        preferences.assistKnown = ["claude": Self.models]
        let view = SettingsView(preferences: preferences)
        view.select(SettingsView.assistTab)
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 560, height: 620), styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        // 실행 파일의 경로는 길면 가운데를 줄인다.
        let faults = Screen.faults(in: view).filter { !$0.hasPrefix("잘린 글: Label “/") }
        #expect(faults.isEmpty, "\(faults)")
        try Screen.shoot(view, "assist-settings")
        #expect(view.descendants(ChoiceField.self).filter { !$0.isHiddenOrHasHiddenAncestor }.count == 3)
        preferences.assistIsOn = false
        view.layoutSubtreeIfNeeded()
        #expect(view.descendants(ChoiceField.self).filter { !$0.isHiddenOrHasHiddenAncestor }.isEmpty, "끄면 고를 것이 없다")
    }

    nonisolated private static let five = ["low", "medium", "high", "xhigh", "max"].map { AssistModel.Effort($0) }
    nonisolated fileprivate static let models = [
        AssistModel(id: "opus", name: "Opus 5.6", efforts: five), AssistModel(id: "sonnet", name: "Sonnet 5.6", efforts: five, isUsual: true), AssistModel(id: "haiku", name: "Haiku 5.5", efforts: five),
        AssistModel(id: "claude-opus-5-5", name: "Opus 5.5", isOlder: true), AssistModel(id: "claude-haiku-4-5", name: "Haiku 4.5", isOlder: true),
    ]

    @Test("도구가 알려 준 정식 이름으로 고르고, 저절로 정하면 답할 모델을 말한다")
    func modelNames() async throws {
        let stage = try open("say 네")
        let preferences = stage.window.preferences
        // 0.4.0에서 고른 값이 그대로 골라져 있다.
        preferences.assistModels["claude"] = "opus"
        #expect(try stage.menu() == ["기본값", "opus ✓", "모델 목록을 가져올 수 없습니다 –"])
        #expect(try stage.menu() == ["기본값", "opus ✓", "모델 목록을 가져오는 중입니다 –"], "열 때마다 다시 묻는다")
        while !AssistCenter.shared.listing.isEmpty { await Task.yield() }
        #expect(stage.panel.composer.descendants(Chip.self).contains { $0.toolTip == "AI와 모델 선택" && $0.accessibilityLabel() == "Claude · opus" })
        preferences.assistKnown["claude"] = Self.models
        #expect(try stage.menu() == ["기본값(Sonnet 5.6)", "Opus 5.6 ✓", "Sonnet 5.6", "Haiku 5.5", "—", "[이전 모델]", "Opus 5.5", "Haiku 4.5"])
        #expect(stage.panel.composer.descendants(Chip.self).contains { $0.toolTip == "AI와 모델 선택" && $0.accessibilityLabel() == "Claude · Opus 5.6" })
        preferences.assistModels["claude"] = nil
        #expect(try stage.menu().first == "기본값(Sonnet 5.6) ✓")
        #expect(stage.panel.composer.descendants(Chip.self).contains { $0.toolTip == "AI와 모델 선택" && $0.accessibilityLabel() == "Claude · Sonnet 5.6" })
        // 설정에서도 같은 말이다.
        let pane = AssistPane(preferences: preferences, center: AssistCenter.shared)
        let field = try #require(pane.descendants(ChoiceField.self).first { $0.toolTip == "모델" })
        #expect(field.options.map(\.title) == ["기본값(Sonnet 5.6)", "Opus 5.6", "Sonnet 5.6", "Haiku 5.5", "Opus 5.5", "Haiku 4.5"])
        #expect(field.options.map(\.group) == [nil, nil, nil, nil, "이전 모델", "이전 모델"])
        field.choose("claude-opus-5-5")
        #expect(preferences.assistModels["claude"] == "claude-opus-5-5")
    }

    @Test("추론 강도는 고른 모델의 것이고, 없으면 그보다 낮은 것 가운데 가장 높은 것이다")
    func efforts() {
        let four = ["low", "medium", "high", "max"].map { AssistModel.Effort($0) }
        let claude = AssistAgent(kind: "claude", program: "/x", status: .signedIn, model: "sonnet", effort: "low")
        let known = Self.models + [AssistModel(id: "opus-4-6", name: "Opus 4.6", efforts: four), AssistModel(id: "new", name: "New", efforts: [.init("turbo"), .init("high")])]
        func of(_ chosen: String?, _ wanted: String?, _ known: [AssistModel]) -> ModelChoices { ModelChoices(claude, chosen: chosen, wanted: wanted, known: known, isAsking: false) }
        // 고르지 않았으면 도구에 줄 두컴의 기본값이다.
        #expect(of(nil, nil, known).sent == .init(model: "sonnet", effort: "low"))
        #expect(of("opus", "xhigh", known).sent == .init(model: "opus", effort: "xhigh"))
        #expect(of("opus-4-6", "xhigh", known).sent == .init(model: "opus-4-6", effort: "high"))
        #expect(of("opus-4-6", "xhigh", known).effort == "high", "보이는 것도 보낼 것이다")
        #expect(of("new", "low", known).sent.effort == "high", "더 낮은 것이 없으면 가장 낮은 것이다")
        // 강도를 받지 않는 모델에는 주지 않고 고를 칸도 없다.
        #expect(of("claude-haiku-4-5", "high", known).sent == .init(model: "claude-haiku-4-5", effort: nil))
        #expect(of("claude-haiku-4-5", "high", known).efforts.isEmpty)
        // 차례를 모르는 값은 그것을 받는 모델에만 준다.
        #expect(of("new", "turbo", known).sent.effort == "turbo")
        #expect(of("opus", "turbo", known).sent == .init(model: "opus", effort: nil))
        // 목록을 모르면 고른 그대로 보내고, 목록에 없는 모델에는 받는지 모르는 강도를 주지 않는다.
        #expect(of("opus", "high", []).sent == .init(model: "opus", effort: "high"))
        #expect(of("mine", "high", known).sent == .init(model: "mine", effort: nil))
        let words = ["low", "medium", "high", "xhigh", "max", "turbo"].map { ModelChoices.name(ofEffort: $0) }
        #expect(words == ["낮음", "보통", "높음", "매우 높음", "최대", "turbo"])
        // 모델을 정하지 않고 보내는 도구에는 여전히 정하지 않는다.
        let codex = AssistAgent(kind: "codex", program: "/x", status: .signedIn, model: nil, effort: "low")
        let gpt = [AssistModel(id: "gpt-6.3-astra", name: "GPT-6.3-Astra", efforts: Self.five, isUsual: true)]
        #expect(ModelChoices(codex, chosen: nil, wanted: "max", known: gpt, isAsking: false).sent == .init(model: nil, effort: "max"))
    }

    @Test("강도가 이름에 든 Gemini도 모델과 강도로 고르고, 도구가 준 이름표로 보낸다")
    func gemini() {
        let agy = AssistAgent(kind: "agy", program: "/x", status: .signedIn, model: "gemini-4-hydrogen-low")
        func model(_ id: String, _ name: String, _ levels: [String], isUsual: Bool = false) -> AssistModel { AssistModel(id: id, name: name, efforts: levels.map { .init($0, model: "\(id)-\($0)") }, isUsual: isUsual) }
        let known = [model("gemini-4-neon", "Gemini Neon", ["low", "medium", "high", "xhigh"]), model("gemini-4-carbon", "Gemini Carbon", ["low", "medium", "high"]), model("gemini-4-hydrogen", "Gemini Hydrogen", ["low", "high"], isUsual: true)]
        func of(_ chosen: String?, _ wanted: String?, _ known: [AssistModel]) -> ModelChoices { ModelChoices(agy, chosen: chosen, wanted: wanted, known: known, isAsking: false) }
        let usual = of(nil, nil, known)
        #expect(usual.usual == "기본값(Gemini Hydrogen)" && usual.effort == "low" && usual.sent == .init(model: "gemini-4-hydrogen-low"))
        #expect(of("gemini-4-neon", "xhigh", known).sent == .init(model: "gemini-4-neon-xhigh"))
        #expect(of("gemini-4-carbon", "xhigh", known).sent == .init(model: "gemini-4-carbon-high"))
        // 0.4.0에서 고른 이름표를 같은 모델과 강도로 읽는다. 목록을 받기 전에는 그대로 보낸다.
        let old = of("gemini-4-neon-high", nil, known)
        #expect(old.chosen == "gemini-4-neon" && old.effort == "high" && old.sent == .init(model: "gemini-4-neon-high"))
        #expect(of("gemini-4-neon-high", nil, []).sent == .init(model: "gemini-4-neon-high"))
        // 그 뒤에 강도만 바꾸면 그 모델의 다른 강도다.
        #expect(of("gemini-4-neon-high", "medium", known).sent == .init(model: "gemini-4-neon-medium"))
        #expect(ModelChoices.merge(known, into: known, chosen: "gemini-4-neon-high") == known)
        // 강도를 모르는 모델로 바꿔도 부를 이름은 있다.
        #expect(of("gemini-4-neon", nil, known).sent.model == "gemini-4-neon-low" && of("gemini-4-neon", nil, known).effort == "low")
    }

    @Test("0.4.0에서 고른 Gemini의 이름표를 목록을 받을 때 모델과 강도로 옮겨 적는다")
    func oldLabel() async throws {
        let stage = try open("say 네")
        let (preferences, center) = (stage.window.preferences, AssistCenter.shared)
        center.pretend(AssistAgents(path: "/usr/bin", agents: [AssistAgent(kind: "agy", program: "/x", status: .signedIn, model: "gemini-4-hydrogen-low")]))
        preferences.assistModels["agy"] = "gemini-4-neon-high"
        center.list = { _, _, _ in [AssistModel(id: "gemini-4-neon", name: "Gemini Neon", efforts: [.init("low", model: "gemini-4-neon-low"), .init("high", model: "gemini-4-neon-high")])] }
        center.refreshModels(for: preferences)
        while !center.listing.isEmpty { await Task.yield() }
        #expect(preferences.assistModels["agy"] == "gemini-4-neon" && preferences.assistEfforts["agy"] == "high")
        // 그 강도가 나중에 없어지면 남은 것 가운데서 고른다.
        let less = [AssistModel(id: "gemini-4-neon", name: "Gemini Neon", efforts: [.init("low", model: "gemini-4-neon-low")])]
        #expect(ModelChoices(center.agent("agy")!, chosen: "gemini-4-neon", wanted: "high", known: less, isAsking: false).sent == .init(model: "gemini-4-neon-low"))
    }

    @Test("고른 모델과 강도가 실제로 띄운 명령에 있고, 다시 하기도 그때 고른 것을 쓴다")
    func effortSent() throws {
        let stage = try open("die 망가짐")
        let preferences = stage.window.preferences
        preferences.assistKnown["claude"] = Self.models
        (preferences.assistModels["claude"], preferences.assistEfforts["claude"]) = ("opus", "xhigh")
        stage.send("다듬어 줘")
        stage.finish()
        #expect(stage.read("launched").contains("--model opus --effort xhigh"), "\(stage.read("launched"))")
        // 강도가 없는 모델로 바꾸면 주지 않는다. 고른 값은 남아 원래 모델로 돌아오면 살아난다.
        preferences.assistModels["claude"] = "claude-haiku-4-5"
        stage.assistant.again()
        stage.finish()
        let last = try #require(stage.read("launched").split(separator: "\n").last)
        #expect(last.contains("--model claude-haiku-4-5") && !last.contains("--effort"), "\(last)")
        preferences.assistModels["claude"] = nil
        stage.assistant.again()
        stage.finish()
        #expect(try #require(stage.read("launched").split(separator: "\n").last).contains("--model sonnet --effort xhigh"))
    }

    @Test("새 목록에서 사라진 모델을 바꾸지 않고 그렇다고 말하며, 묻지 못했을 때와 가린다")
    func goneModel() async throws {
        let stage = try open("say 네")
        let (preferences, center) = (stage.window.preferences, AssistCenter.shared)
        (preferences.assistKnown["claude"], preferences.assistModels["claude"]) = (Self.models, "claude-opus-5-5")
        // 묻지 못했으면 아무것도 바꾸지 않는다.
        center.search = { [agents = try #require(center.found)] _ in agents }
        center.list = { _, _, _ in [] }
        center.look(for: preferences)
        while center.isLooking || !center.listing.isEmpty { await Task.yield() }
        #expect(preferences.assistKnown["claude"] == Self.models)
        #expect(try stage.menu().contains("Opus 5.5 ✓"))
        // 온 목록에 없으면 이름을 남기고 쓸 수 없다고 한다. 다른 AI의 것은 그대로다.
        let asked = Asked()
        center.list = { agent, path, _ in
            await asked.add(agent.kind)
            return Array(Self.models.prefix(3))
        }
        center.refreshModels(for: preferences)
        while !center.listing.isEmpty { await Task.yield() }
        #expect(await asked.kinds == ["claude"], "받지 못했으면 곧 다시 묻고, 로그인하지 않은 AI에는 묻지 않는다")
        center.refreshModels(for: preferences)
        #expect(center.listing.isEmpty, "받았으면 한 시간 안에는 다시 묻지 않는다")
        center.refreshModels(for: preferences, now: Date().addingTimeInterval(3700))
        #expect(center.listing == ["claude"])
        while !center.listing.isEmpty { await Task.yield() }
        #expect(stage.panel.composer.descendants(Chip.self).contains { $0.accessibilityLabel() == "Claude · Opus 5.5 · 사용할 수 없음" }, "요청 칸도 같은 말을 한다")
        #expect(preferences.assistModels["claude"] == "claude-opus-5-5")
        #expect(try stage.menu() == ["기본값(Sonnet 5.6)", "Opus 5.6", "Sonnet 5.6", "Haiku 5.5", "—", "[이전 모델]", "Opus 5.5 · 사용할 수 없음 ✓"])
        // 다른 것을 고르면 없는 것은 더 보이지 않는다.
        preferences.assistModels["claude"] = "opus"
        #expect(try !stage.menu().contains { $0.hasPrefix("Opus 5.5") })
    }

    @Test("받은 모델의 목록이 다음에 켤 때도 있고, 옛 꼴의 것은 읽지 않는다")
    func modelsKept() throws {
        let name = "doocom-models-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        store.set(["claude": [["opus", "Opus"]]], forKey: "assistKnown")
        let first = Preferences(store: store)
        #expect(first.assistKnown.isEmpty)
        first.assistKnown = ["claude": Self.models]
        #expect(Preferences(store: store).assistKnown == ["claude": Self.models])
    }

    @Test("WebP는 문서에 넣을 수 있는 꼴로 바꾸고, 투명한 곳은 남기며, 움직이는 것은 첫 장면이다")
    func webp() throws {
        let folder = try temporaryFolder()
        func read(_ name: String, _ base64: String, taken: [AttachmentReader.Named] = []) throws -> AttachmentReader.Read {
            let url = folder.appending(path: name)
            try #require(Data(base64Encoded: base64)).write(to: url)
            return try AttachmentReader.read(url, taken: taken)
        }
        // 바꾼 사본은 디스크에 남지 않는다.
        func copies() throws -> Set<String> { Set(try FileManager.default.contentsOfDirectory(atPath: FileManager.default.temporaryDirectory.path).filter { $0.hasPrefix("assist-") }.filter { ["로고.png", "사진.png"].contains(try FileManager.default.contentsOfDirectory(atPath: FileManager.default.temporaryDirectory.appending(path: $0).path).first) }) }
        let before = try copies()
        // 4×4 그림. 왼쪽 위의 점 하나가 투명하다.
        let clear = "UklGRiIAAABXRUJQVlA4TBUAAAAvA8AAEA8wHoM8PPMf8LjDQ0T/wwEA"
        let own = try read("로고.webp", clear)
        #expect(own.file.name == "로고.png" && own.url.lastPathComponent == "로고.webp")
        let (png, suffix) = try AttachmentReader.portable(try #require(Data(base64Encoded: clear)))
        let image = try #require(NSBitmapImageRep(data: png))
        #expect(suffix == "png" && image.colorAt(x: 0, y: 0)?.alphaComponent == 0 && image.colorAt(x: 3, y: 3)?.alphaComponent == 1)
        // 빨강, 파랑의 두 장면
        let moving = "UklGRoQAAABXRUJQVlA4WAoAAAACAAAAAwAAAwAAQU5JTQYAAAAAAAAAAABBTk1GKAAAAAAAAAAAAAMAAAMAAGQAAAJWUDhMDwAAAC8DwAAABxD9j/4HIqL/AQBBTk1GKAAAAAAAAAAAAAMAAAMAAGQAAABWUDhMDwAAAC8DwAAABxDR//4HIqL/AQA="
        let still = try AttachmentReader.portable(try #require(Data(base64Encoded: moving))).data
        let first = try #require(NSBitmapImageRep(data: still)?.colorAt(x: 1, y: 1))
        #expect(first.redComponent > 0.9 && first.blueComponent < 0.1)
        #expect(throws: (any Error).self) { try read("깨짐.webp", "AAAA") }
        // 이름만 jpg인 WebP도 바꾼다.
        let odd = try read("사진.jpg", clear)
        #expect(odd.file.name == "사진.png" && odd.url.lastPathComponent == "사진.jpg")
        #expect(try copies() == before)
    }

    @Test("형식을 바꾼 이름이 다른 파일과 겹치면 다르게 짓고, 같은 파일이면 앞의 이름을 쓴다")
    func attachmentNames() {
        let name = { AttachmentReader.name($0, as: $1, taken: $2) }
        let logo = AttachmentReader.Named(name: "로고.png", original: "로고.webp")
        #expect(name("로고.webp", "png", []) == "로고.png")
        #expect(name("로고.webp", "png", [.init(name: "로고.png", original: "로고.png")]) == "로고 (webp).png")
        #expect(name("로고.webp", "png", [logo]) == "로고.png", "같은 파일을 다시 붙였다")
        #expect(name("로고.png", "png", [logo]) == "로고 (png).png", "WebP에서 바꾼 것이 이미 그 이름이다")
        #expect(name("로고.png", "png", [logo, .init(name: "로고 (png).png", original: "다른 것")]) == "로고 (png 2).png")
        #expect(name("보고서.hwpx", "hwpx", [logo]) == "보고서.hwpx")
    }

    @Test("보내지 못해 돌아온 폴더를 떼고 다시 하면, 뗀 것은 가지 않는다")
    func detachedFolderThenAgain() async throws {
        let stage = try open("say 네")
        let folder = stage.folder.appending(path: "자료")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try "숨길 글".write(to: folder.appending(path: "숨길 파일.txt"), atomically: true, encoding: .utf8)
        let file = stage.folder.appending(path: "메모.txt")
        try "뗄 메모".write(to: file, atomically: true, encoding: .utf8)
        stage.panel.attach([folder, file])
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 2 }
        // AI가 일할 폴더를 만들 수 없어 엔진이 받지 않는다.
        let place = stage.folder.appending(path: "ai")
        try? FileManager.default.removeItem(at: place)
        try Data().write(to: place)
        stage.send("봐")
        #expect(stage.assistant.attached.count == 2 && !stage.assistant.isWorking, "\(stage.assistant.turns)")
        for own in stage.assistant.attached { stage.assistant.detach(own.id) }
        try FileManager.default.removeItem(at: place)
        stage.assistant.again()
        stage.finish()
        let asks = stage.read("asks")
        #expect(!asks.isEmpty && !asks.contains("숨길 파일") && !asks.contains("메모"), "\(asks.prefix(600))")
    }

    @Test("다른 탭에서 치는 동안 끝난 답은 제 문서에만 들어가고, 그 탭으로 돌아올 때까지 새 답이 있다고 알린다")
    func behindTab() throws {
        let allows = NSWindow.allowsAutomaticWindowTabbing
        defer { NSWindow.allowsAutomaticWindowTabbing = allows }
        NSWindow.allowsAutomaticWindowTabbing = false
        let stage = try open(#"""
            wait go
            call edit {"ops": [{"do": "text.insert", "with": {"at": "s1/p3@0", "text": "AI가 넣은 글"}}]}
            say 고쳤습니다
            """#)
        let other = Bench(try Report.make())
        let (own, second) = (try #require(stage.window.window), try #require(other.window.window))
        Tabs.insert(second, after: own)
        stage.send("고쳐 줘")
        Tabs.select(second)
        other.page.insertText("사람이 친 글", replacementRange: NSRange(location: NSNotFound, length: 0))
        stage.touch("go")
        stage.finish()
        #expect(stage.window.session.paragraphs.contains { $0.text.contains("AI가 넣은 글") } && !stage.window.session.paragraphs.contains { $0.text.contains("사람이 친 글") })
        #expect(other.session.paragraphs.contains { $0.text.contains("사람이 친 글") } && !other.session.paragraphs.contains { $0.text.contains("AI가 넣은 글") })
        #expect(stage.assistant.hasNews)
        Tabs.select(own)
        // 본 답의 표시는 새로 고치기를 기다리지 않고 바로 사라진다.
        #expect((stage.window.workspace.sidebar.open.table.dataSource as? OpenTable)?.all.map(\.mark).contains(.news) == false)
        stage.window.refreshNow()
        #expect(!stage.assistant.hasNews)
        Tabs.detach(second)
        for window in [own, second] { window.close() }
    }

    @Test("폴더를 붙이면 이름만 먼저 가고, 끈 파일은 가지 않는다. 읽은 파일을 답 아래에 보이고, 빼면 다음부터 없다")
    func folders() async throws {
        let stage = try open("say 네")
        let folder = stage.folder.appending(path: "자료")
        try FileManager.default.createDirectory(at: folder.appending(path: "회의"), withIntermediateDirectories: true)
        for (name, text) in [("메모.txt", "매출은 99억 원이다"), ("비밀.txt", "비밀이다"), ("회의/1차.md", "참석 셋"), ("압축.zip", "PK\0")] { try text.write(to: folder.appending(path: name), atomically: true, encoding: .utf8) }
        // PDF의 글과 TIFF 그림은 앱이 바꾼다.
        let view = NSTextView(frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        view.string = "예산은 오십억이다"
        try view.dataWithPDF(inside: view.bounds).write(to: folder.appending(path: "예산.pdf"))
        let picture = try Data(contentsOf: URL(filePath: #filePath).appending(path: "../../../../apps/cli/tests/common/stripes.png").standardized)
        try #require(NSBitmapImageRep(data: picture)?.tiffRepresentation).write(to: folder.appending(path: "도장.tiff"))
        stage.panel.attach([folder])
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 1 }
        let own = try #require(stage.assistant.attached.first?.folder)
        try await stage.yield("글을 다 읽지 않는다") { own.listing.waiting == 0 }
        func chip() throws -> Chip { try #require(stage.panel.composer.descendants(Chip.self).last { $0.accessibilityLabel()?.hasPrefix("자료") == true }) }
        #expect(try chip().accessibilityLabel() == "자료 · 파일 5개")
        // 조각을 누르면 목록이 뜬다. 하나를 끈다.
        let pop = AssistPanel.pop
        defer { AssistPanel.pop = pop }
        var card: FolderCard?
        AssistPanel.pop = { popover, _ in card = popover.contentViewController?.view as? FolderCard }
        _ = try chip().accessibilityPerformPress()
        let shown = try #require(card)
        shown.frame.size = shown.fittingSize
        shown.layoutSubtreeIfNeeded()
        #expect(shown.listing.files.map(\.path) == ["도장.tiff", "메모.txt", "비밀.txt", "예산.pdf", "회의/1차.md"] && shown.listing.files.allSatisfy { $0.trouble == nil }, "\(shown.listing.files)")
        #expect(FolderCard.told(shown.listing) == "제외됨: 붙일 수 없는 형식 1개")
        let window = NSWindow(contentRect: shown.frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.contentView = shown
        shown.layoutSubtreeIfNeeded()
        let boxes = shown.descendants(CheckBox.self)
        try #require(boxes.first { $0.title == "비밀.txt" }).press()
        #expect(try chip().accessibilityLabel() == "자료 · 파일 4개" && boxes.first { $0.title == "모두" }?.state == .mixed)
        // 글쇠로는 목록에서 줄을 골라 스페이스로 끄고 켠다. 끈 뒤에도 초점과 줄이 그대로다.
        let list = try #require(shown.descendants(NSTableView.self).first)
        #expect(FocusOrder.stops(in: shown).contains(list) && !boxes.contains { $0.title != "모두" && $0.acceptsFirstResponder })
        window.makeFirstResponder(list)
        #expect(list.selectedRow == 0)
        list.selectRowIndexes([4], byExtendingSelection: false)
        for count in [3, 4] {
            list.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: 0x31)))
            #expect(try chip().accessibilityLabel() == "자료 · 파일 \(count)개")
            #expect(window.firstResponder === list && list.selectedRow == 4 && boxes.allSatisfy { $0.window === window })
        }
        for (look, appearance) in Screen.appearances {
            window.appearance = NSAppearance(named: appearance)
            try Screen.shoot(shown, "폴더-\(look)")
        }
        #expect(Screen.faults(in: shown).isEmpty, "\(Screen.faults(in: shown))")
        let id = { (path: String) in own.listing.files.first { $0.path == path }?.id ?? "" }
        let see = { (path: String) in #"call read {"view": "attachment", "name": "\#(id(path))"}"# }
        try [see("예산.pdf"), see("도장.tiff"), see("비밀.txt"), "say 예산은 오십억입니다", "---", "say 네", "---", "say 네"].joined(separator: "\n").write(to: stage.folder.appending(path: "script"), atomically: true, encoding: .utf8)
        stage.send("예산이 얼마야")
        stage.finish()
        let asks = stage.read("asks").split(separator: "\n")
        #expect(asks[0].contains("메모.txt") && !asks[0].contains("99억") && !asks[0].contains("비밀") && !asks[0].contains(#""type": "image""#), "\(asks[0])")
        let answers = stage.read("answers").split(separator: "\n")
        #expect(answers[0].contains("오십억") && answers[1].contains("image/png") && answers[2].contains("꺼 둔"), "\(answers)")
        #expect(stage.assistant.turns.last?.read == ["예산.pdf", "도장.tiff"])
        let read = try #require(stage.panel.descendants(TurnView.self).last?.descendants(ReadList.self).first)
        try #require(read.descendants(ToolButton.self).first { $0.title == "읽은 파일 2개" }).press()
        #expect(read.descendants(Label.self).contains { !$0.isHiddenOrHasHiddenAncestor && $0.stringValue == "예산.pdf\n도장.tiff" })
        // 보낸 조각에서도 목록을 띄우고 뺀다. 이름이 같은 다른 폴더는 어디 있는 것인지 덧붙는다.
        #expect(stage.assistant.kept.map(\.name) == ["자료"])
        let other = stage.folder.appending(path: "작년/자료")
        try FileManager.default.createDirectory(at: other, withIntermediateDirectories: true)
        try "작년".write(to: other.appending(path: "가.txt"), atomically: true, encoding: .utf8)
        stage.panel.attach([other])
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 1 }
        #expect(stage.assistant.attached.map(\.name) == ["자료 (작년)"])
        stage.assistant.drop(try #require(stage.assistant.kept.first?.id))
        stage.send("또")
        stage.finish()
        let last = String(stage.read("asks").split(separator: "\n").last ?? "")
        #expect(last.contains("뺀 폴더") && last.contains("가.txt") && !last.contains("메모.txt") && stage.assistant.turns.last?.read == [], "\(last)")
        // 새 대화를 시작하면 읽던 폴더는 늦게 와도 붙지 않는다.
        stage.panel.attach([folder])
        stage.assistant.startOver()
        try await stage.yield("끝나지 않는다") { stage.assistant.reading.isEmpty }
        #expect(stage.assistant.attached.isEmpty && stage.assistant.kept.isEmpty)
        stage.panel.attach([FileManager.default.homeDirectoryForCurrentUser])
        try await stage.yield("끝나지 않는다") { stage.assistant.reading.isEmpty }
        #expect(stage.assistant.attached.isEmpty && stage.window.workspace.status.message?.text.contains("홈 폴더") == true)
        // 창을 닫아도 늦게 온 폴더는 붙지 않는다.
        stage.panel.attach([folder])
        stage.assistant.close()
        try await stage.yield("끝나지 않는다") { stage.assistant.reading.isEmpty }
        #expect(stage.assistant.attached.isEmpty)
    }

    @Test("앞에서 붙인 그림을 다음 요청에서 넣고, 뺀 뒤에는 다시 하기로도 가지 않는다")
    func keptAttachments() async throws {
        let put = #"call edit {"ops": [{"do": "picture.insert", "with": {"at": "s1/p1", "file": "도장.png"}}]}"#
        let stage = try open("say 네\n---\n\(put)\nsay 넣었습니다\n---\ndie 망가짐")
        let picture = stage.folder.appending(path: "도장.png")
        try FileManager.default.copyItem(at: URL(filePath: #filePath).appending(path: "../../../../apps/cli/tests/common/stripes.png").standardized, to: picture)
        #expect(!stage.panel.descendants(IdeaRow.self).contains { $0.accessibilityLabel()?.contains("붙인 그림") == true })
        stage.panel.attach([picture])
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 1 }
        #expect(stage.panel.descendants(IdeaRow.self).contains { $0.accessibilityLabel()?.contains("붙인 그림을 문서에 넣기") == true })
        stage.send("이게 뭐야")
        stage.finish()
        #expect(stage.assistant.attached.isEmpty && stage.assistant.kept.map(\.name) == ["도장.png"])
        stage.send("그걸 넣어 줘")
        stage.finish()
        #expect(stage.assistant.turns.last?.changed ?? 0 > 0, "\(stage.assistant.turns)")
        let asks = stage.read("asks").split(separator: "\n")
        #expect(asks[0].contains(#""type": "image""#) && !asks[1].contains(#""type": "image""#))
        // 조각을 누르면 크게 보거나 뺀다.
        let popUp = DocumentWindowController.popUp
        defer { DocumentWindowController.popUp = popUp }
        var menu: NSMenu?
        DocumentWindowController.popUp = { own, _, _ in menu = own }
        func chip() throws -> Chip { try #require(stage.panel.descendants(TurnView.self).first?.descendants(Chip.self).first) }
        _ = try chip().accessibilityPerformPress()
        #expect(menu?.items.map(\.title) == ["확대하여 보기", "이 대화에서 제거"])
        if #available(macOS 14.4, *) { #expect(menu?.items.last?.subtitle?.contains("회수할 수 없으며") == true) }
        // 실패한 요청에 붙인 것을 빼고 다시 하면 가지 않는다.
        try FileManager.default.copyItem(at: picture, to: stage.folder.appending(path: "사진.png"))
        stage.panel.attach([stage.folder.appending(path: "사진.png")])
        try await stage.yield("붙지 않는다") { stage.assistant.attached.count == 1 }
        stage.send("이것도")
        stage.finish()
        #expect(stage.assistant.kept.map(\.name) == ["도장.png", "사진.png"])
        for own in stage.assistant.kept { stage.assistant.drop(own.id) }
        #expect(try chip().accessibilityLabel() == "도장.png · 제거됨")
        try "say 네".write(to: stage.folder.appending(path: "script"), atomically: true, encoding: .utf8)
        stage.assistant.again()
        stage.finish()
        let last = try #require(stage.read("asks").split(separator: "\n").last)
        #expect(!last.contains(#""type": "image""#) && !last.contains("사진.png: 그림") && !last.contains("도장.png: 그림"), "\(last)")
        #expect(stage.assistant.turns.last?.chips == [])
        // 새 대화에는 아무것도 없다.
        stage.assistant.startOver()
        #expect(stage.assistant.kept.isEmpty && stage.assistant.dropped.isEmpty)
    }

    @Test("한도를 넘어 놓은 자료를 그 답과 다시 한 답에 적어 두고, 메모리에서도 놓으며, 이번 것만으로 넘으면 보내기 전에 막는다")
    func overfull() throws {
        let stage = try open("say 네\n---\ndie 망가짐")
        func attach(_ name: String, _ size: Int) throws -> AssistAttachment {
            let url = stage.folder.appending(path: name)
            try Data(repeating: 0x61, count: size).write(to: url)
            let own = try AssistAttachment(opening: url)
            stage.assistant.attach(own, from: url, original: name)
            return own
        }
        weak var first: AssistAttachment?
        // 화면이 지운 조각은 풀이 비워질 때 사라진다.
        try autoreleasepool {
            first = try attach("고른 글.txt", 19 << 20)
            for at in 1..<5 { _ = try attach("\(at).txt", 19 << 20) }
            stage.send("봐")
            stage.finish()
            #expect(stage.assistant.kept.count == 5 && first != nil)
            _ = try attach("새것.txt", 19 << 20)
            stage.send("또 봐")
            stage.finish()
        }
        func told() -> Bool { stage.panel.descendants(Label.self).contains { !$0.isHiddenOrHasHiddenAncestor && $0.stringValue.contains("오래된 자료를 제거했습니다: 고른 글.txt") } }
        #expect(stage.assistant.kept.map(\.name) == ["1.txt", "2.txt", "3.txt", "4.txt", "새것.txt"] && told())
        #expect(first == nil, "놓은 자료를 지난 요청의 조각이 쥐고 있지 않다")
        #expect(stage.panel.descendants(TurnView.self).first?.descendants(Chip.self).first?.accessibilityLabel() == "고른 글.txt · 제거됨")
        stage.assistant.again()
        stage.finish()
        #expect(told() && stage.assistant.kept.count == 5)
        for own in ["가.txt", "나.txt", "다.txt", "라.txt", "마.txt", "바.txt"] { _ = try attach(own, 19 << 20) }
        #expect(stage.assistant.isOverfull && !stage.assistant.send("봐"))
        #expect(stage.panel.composer.descendants(NSView.self).contains { $0.toolTip?.contains("100MB를 넘습니다") == true })
        #expect(stage.assistant.attached.count == 6, "붙인 것은 그대로다")
    }

    @Test("붙여 넣은 화면 그림은 보내기 전에 떼거나 새 대화를 시작하거나 창을 닫으면 디스크에서도 지운다")
    func pastedPictures() async throws {
        let stage = try open("say 네\n---\nsay 네")
        func paste(_ name: String) throws -> URL {
            let url = try AttachmentReader.keep(try Data(contentsOf: URL(filePath: #filePath).appending(path: "../../../../apps/cli/tests/common/stripes.png").standardized), named: name)
            stage.assistant.attach(try AssistAttachment(opening: url), from: url, original: name)
            return url
        }
        func isThere(_ url: URL) -> Bool { FileManager.default.fileExists(atPath: url.path) }
        let first = try paste("하나.png")
        stage.assistant.detach(try #require(stage.assistant.attached.first).id)
        #expect(!isThere(first))
        let second = try paste("둘.png")
        stage.send("봐")
        stage.finish()
        #expect(isThere(second))
        // 보낸 뒤에 빼면 지운다. 없는 파일을 열 수 있는 것처럼 보이지 않는다.
        func chip() throws -> Chip { try #require(stage.panel.descendants(TurnView.self).first?.descendants(Chip.self).first) }
        #expect(try chip().accessibilityRole() == .popUpButton)
        stage.assistant.drop(try #require(stage.assistant.kept.first).id)
        #expect(try !isThere(second) && chip().accessibilityLabel() == "둘.png · 제거됨" && chip().accessibilityRole() == .staticText)
        let third = try paste("셋.png")
        stage.assistant.startOver()
        #expect(!isThere(second) && isThere(third) && stage.assistant.attached.map(\.name) == ["셋.png"], "아직 보내지 않은 것은 칸에 적던 글처럼 남는다")
        stage.assistant.close()
        #expect(!isThere(third))
        // 읽지 못한 것도 남기지 않는다. 받는 크기를 넘는 그림이다.
        let large = try AttachmentReader.keep(Data(count: 30_000_000), named: "넷.png")
        stage.panel.attach([large])
        for _ in 0..<300 where isThere(large) { try await Task.sleep(for: .milliseconds(10)) }
        #expect(!isThere(large))
        // 사람의 파일은 지우지 않는다.
        let own = stage.folder.appending(path: "내 것.txt")
        try "글".write(to: own, atomically: true, encoding: .utf8)
        AttachmentReader.forget(own)
        #expect(isThere(own))
    }

    @Test("연결 셋의 로고가 밝은 바탕과 어두운 바탕에서 모두 보인다")
    func marks() throws {
        for kind in AssistCenter.order {
            for dark in [false, true] {
                let image = try #require(AgentMark.image(kind, dark: dark), "\(kind)")
                #expect(abs(image.size.width - image.size.height) < 1)
                // 바탕과 뚜렷이 다른 점이 있어야 보인다.
                let ground: CGFloat = dark ? 0.15 : 0.97
                let own = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 32, pixelsHigh: 32, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
                NSGraphicsContext.saveGraphicsState()
                NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: own)
                NSColor(white: ground, alpha: 1).setFill()
                CGRect(x: 0, y: 0, width: 32, height: 32).fill()
                image.draw(in: CGRect(x: 0, y: 0, width: 32, height: 32))
                NSGraphicsContext.restoreGraphicsState()
                let seen = (0..<32).flatMap { x in (0..<32).compactMap { own.colorAt(x: x, y: $0) } }.filter { Contrast.ratio($0, NSColor(srgbRed: ground, green: ground, blue: ground, alpha: 1)) > 2 }
                #expect(seen.count > 60, "\(kind) \(dark): \(seen.count)")
            }
        }
    }

    @Test("좁은 창에서는 사이드바를 접고, 더 좁으면 본문 위에 겹친다")
    func floats() {
        var view = ViewOptions(sidebar: true)
        view.assist = true
        let wide = PanelRule.visible(view, width: 1300)
        #expect(wide == Panels(sidebar: true, inspector: false, assist: true, floats: false))
        #expect(PanelRule.visible(view, width: 1000) == Panels(sidebar: false, inspector: false, assist: true, floats: false))
        #expect(PanelRule.visible(view, width: 760) == Panels(sidebar: false, inspector: false, assist: true, floats: true))
        // 방금 ⌘F로 연 사이드바는 접지 않고, 두컴 AI가 본문 위로 겹친다.
        view.favored = .sidebar
        #expect(PanelRule.visible(view, width: 1000) == Panels(sidebar: true, inspector: false, assist: true, floats: true))
    }

    @Test("속성과 두컴 AI의 단추는 저마다 제 판만 켜고 끄고, 물러난 판은 자리가 나면 돌아온다")
    func besideInspector() throws {
        let stage = try open("wait go\nsay 네", size: CGSize(width: 1400, height: 860))
        let (view, bench) = (stage.window.workspace, stage.bench)
        let shown = { () -> Panels in view.layoutSubtreeIfNeeded(); return view.panels }
        stage.window.perform("view.inspector")
        #expect(shown() == Panels(inspector: true, assist: true))
        // 본문 | 속성 | 두컴 AI
        #expect(view.inspector.frame.maxX + 1 == stage.panel.frame.minX && stage.panel.frame.maxX == 1400 && view.scroll.frame.maxX + 1 == view.inspector.frame.minX && view.scroll.frame.width >= PanelRule.pageRoom)
        #expect(Screen.faults(in: view).isEmpty, "\(Screen.faults(in: view))")
        try Screen.shoot(view, "assist-beside-inspector")
        stage.window.perform("view.assist")
        #expect(shown() == Panels(inspector: true) && view.inspector.frame.maxX == 1400)
        stage.window.perform("view.assist")
        stage.window.perform("view.inspector")
        #expect(shown() == Panels(assist: true))
        // 폭이 모자라면 방금 연 쪽이 남는다. 까닭은 한 번만 말한다.
        let said = { view.status.message?.text ?? "" }
        bench.resize(CGSize(width: 1240, height: 860))
        stage.send("봐 줘")
        stage.window.perform("view.inspector")
        #expect(shown() == Panels(inspector: true) && said().contains("두컴 AI를 잠시 접었습니다. 윈도우를 넓히거나 사이드바를 닫으면 함께 보입니다"), "\(said())")
        // 숨은 동안 답이 끝나면 점이 켜진다.
        stage.touch("go")
        stage.finish()
        #expect(stage.assistant.hasNews)
        stage.window.say(nil)
        stage.window.perform("view.assist")
        #expect(shown() == Panels(assist: true) && !said().contains("잠시 접었습니다") && !stage.assistant.hasNews)
        stage.window.perform("view.sidebar")
        #expect(shown() == Panels(sidebar: false, inspector: true, assist: true))
        // 속성에 있던 초점은 두컴 AI를 꺼도 그대로다.
        view.inspector.takeFocus()
        stage.window.perform("view.assist")
        _ = shown()
        #expect(FocusOrder.holds(view.inspector, in: stage.window.window))
        stage.window.perform("view.assist")
        // 둘 다 연 채 ⌘F를 누르면 사이드바가 열리고, 마지막에 연 쪽이 남는다.
        bench.resize(CGSize(width: 1200, height: 860))
        #expect(shown() == Panels(sidebar: false, inspector: true, assist: true))
        stage.window.perform("edit.find")
        #expect(shown() == Panels(assist: true) && !view.scroll.isHidden && view.scroll.frame.width >= PanelRule.pageRoom)
        #expect(FocusOrder.holds(view.sidebar, in: stage.window.window))
        bench.resize(CGSize(width: 1400, height: 860))
        #expect(shown() == Panels(inspector: true, assist: true))
        // 간결 구성에서도 같다.
        stage.window.perform("view.compact")
        #expect(shown() == Panels(inspector: true, assist: true))
        #expect(Screen.faults(in: view).isEmpty, "\(Screen.faults(in: view))")
    }

    @Test("⌘F에 밀려도 까닭을 말하고, 함께 보이게 되면 그 말은 사라진다")
    func yields() throws {
        let stage = try open("say 네", size: CGSize(width: 1200, height: 860))
        for id in ["view.sidebar", "view.inspector"] as [CommandID] { stage.window.perform(id) }
        let said = { stage.window.workspace.status.message?.text }
        #expect(stage.window.state.panels == Panels(sidebar: false, inspector: true, assist: true) && said() == nil)
        stage.window.perform("edit.find")
        #expect(stage.window.state.panels == Panels(inspector: true) && said() == "두컴 AI를 잠시 접었습니다. 윈도우를 넓히거나 사이드바를 닫으면 함께 보입니다", "\(said() ?? "")")
        stage.window.perform("view.sidebar")
        #expect(stage.window.state.panels.right.count == 2 && said() == nil)
        // 속성을 닫았으면 마지막에 연 것은 두컴 AI다. 간결 구성으로 바꿔도 보던 것이 남는다.
        stage.bench.resize(CGSize(width: 1100, height: 860))
        #expect(stage.window.state.panels == Panels(sidebar: false, inspector: true))
        stage.window.perform("view.inspector")
        #expect(stage.window.state.panels == Panels(sidebar: false, assist: true))
        stage.window.perform("view.compact")
        #expect(stage.window.state.panels.right == [.assist])
    }

    @Test("나란한 두 판도 있던 곳에서 새 곳으로 이어져 움직이고, 속성은 두컴 AI의 밑으로 드나든다")
    func slidesBeside() throws {
        let stage = try open("say 네", size: CGSize(width: 1400, height: 860))
        let view = stage.window.workspace
        func press(_ id: CommandID) { stage.window.perform(id); view.layoutSubtreeIfNeeded() }
        func slide(_ own: NSView) -> [CGFloat]? { (own.layer?.animation(forKey: "slide") as? CABasicAnimation).flatMap { [$0.fromValue as? CGFloat, $0.toValue as? CGFloat].compactMap { $0 } } }
        func wait() { let end = Date(timeIntervalSinceNow: 3); while view.isSliding, Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) } }
        let own = WorkspaceView.canMove
        defer { WorkspaceView.canMove = own }
        WorkspaceView.canMove = { _ in true }
        let (inspector, assist) = (InspectorView.width + 1, AssistPanel.width + 1)
        func cut(_ view: NSView) -> [CGFloat]? { (view.layer?.mask?.animation(forKey: "bounds.size.width") as? CABasicAnimation).flatMap { [$0.fromValue as? CGFloat, $0.toValue as? CGFloat].compactMap { $0 } } }
        press("view.inspector")
        #expect(slide(view.inspector) == [inspector, 0] && slide(stage.panel) == [0, 0] && cut(view.inspector) == [0, inspector - 1])
        wait()
        #expect(!view.isSliding && view.inspector.layer?.mask == nil)
        // 두컴 AI가 나가면 속성은 그만큼 따라 옮겨 간다.
        press("view.assist")
        #expect(slide(view.inspector) == [-assist, 0] && slide(stage.panel) == [0, assist] && !stage.panel.isHidden)
        wait()
        #expect(stage.panel.isHidden && view.inspector.frame.maxX == 1400 && slide(view.inspector) == nil && slide(stage.panel) == nil)
        press("view.assist")
        #expect(slide(view.inspector) == [assist, 0] && slide(stage.panel) == [assist, 0])
        wait()
        press("view.inspector")
        #expect(slide(view.inspector) == [0, inspector] && cut(view.inspector) == [inspector - 1, 0] && !view.inspector.isHidden)
        wait()
        #expect(view.inspector.isHidden && view.panels == Panels(assist: true))
        // 자리를 맞바꿀 때는 움직이지 않는다.
        stage.bench.resize(CGSize(width: 1240, height: 860))
        press("view.inspector")
        #expect(!view.isSliding && view.panels == Panels(inspector: true) && stage.panel.isHidden)
    }

    @Test("어두운 화면, 좁은 창, 가장 낮은 창에서도 잘리거나 겹치지 않는다")
    func fits() throws {
        for (name, appearance, size) in [("light", NSAppearance.Name.aqua, CGSize(width: 1240, height: 900)), ("dark", .darkAqua, CGSize(width: 1240, height: 900)), ("narrow", .aqua, CGSize(width: 700, height: 600)), ("least", .aqua, CGSize(width: 640, height: 420))] {
            let stage = try open(Self.edits, size: size)
            stage.window.window?.appearance = NSAppearance(named: appearance)
            #expect(Screen.faults(in: stage.panel).isEmpty, "\(name) 빈 화면: \(Screen.faults(in: stage.panel))")
            try Screen.shoot(stage.window.workspace, "assist-empty-\(name)")
            stage.send("표의 빈칸을 채우고 본문을 다듬어 줘. 숫자는 그대로 둬")
            stage.finish()
            stage.panel.open(stage.assistant.report?.spots.first)
            stage.bench.settle()
            // 고른 곳이 겹친 판에 가리지 않는다.
            if stage.window.state.panels.floats {
                let caret = stage.panel.convert(stage.bench.page.viewRect(stage.bench.session.caret), from: stage.bench.page)
                #expect(caret.maxX < stage.panel.bounds.minX - 40, "\(name): \(caret)")
            }
            // ‘맨 아래로’는 대화 위에 떠 있는 것이다.
            let faults = Screen.faults(in: stage.panel).filter { !$0.contains("맨 아래로") }
            #expect(faults.isEmpty, "\(name): \(faults)")
            try Screen.shoot(stage.window.workspace, "assist-open-\(name)")
        }
    }
}

/// 결과와 화면의 말이 사실과 같은가, 마우스 없이 쓸 수 있는가
extension AssistTests {
    private func text(_ stage: Stage, _ at: String) -> String { stage.bench.session.paragraphs(from: at, limit: 1).first?.text ?? "" }
    private func turn(_ stage: Stage) -> TurnView? { stage.panel.descendants(TurnView.self).last }
    private var focus: (Stage) -> NSResponder? { { $0.window.window?.firstResponder } }

    @Test("묻기만 한 답은 오는 대로 보이고, 답 속의 곳은 끝나기 전에도 쪽 번호로 보인다")
    func streams() throws {
        let stage = try open("say 답은 [s1/p5]에 있습니다\ntouch said\nwait go")
        stage.assistant.mode = .ask
        stage.send("어디 있어?")
        stage.wait("답이 오지 않는다") { stage.has("said") && turn(stage)?.descendant(Prose.self)?.string == "답은 1쪽에 있습니다" }
        #expect(stage.assistant.isWorking)
        // 도중에 모드를 바꿔도 보이던 답은 그대로다.
        stage.assistant.mode = .review
        #expect(turn(stage)?.descendant(Prose.self)?.isHidden == false)
        stage.touch("go")
        stage.finish()
        #expect(turn(stage)?.descendant(Prose.self)?.string == "답은 1쪽에 있습니다")
        // Tab으로 답에 들어가 Return을 누르면 그곳으로 간다.
        let prose = try #require(turn(stage)?.descendant(Prose.self))
        var gone: String?
        prose.onPlace = { gone = $0 }
        stage.window.window?.makeFirstResponder(prose)
        prose.keyDown(with: try key("\t", 0x30))
        #expect(prose.selectedRange() == NSRange(location: 3, length: 2), "\(prose.selectedRange())")
        prose.keyDown(with: try key("\r", 0x24))
        #expect(gone == "s1/p5")
    }

    @Test("일하는 동안 마친 일이 쌓이고, 도구를 쓰지 않을 때는 추론하는 중이라고 말한다. 답이 오면 사라진다")
    func tellsSteps() throws {
        let stage = try open(#"""
            call read {"pages": [1]}
            call read {"find": "예산"}
            call read {"find": "예산"}
            touch read
            wait go
            say 네
            """#)
        stage.send("살펴봐 줘")
        stage.wait("읽지 않는다") { stage.has("read") && stage.assistant.turns.last?.done.last?.times == 2 && stage.assistant.turns.last?.step == "추론하는 중" }
        let own = try #require(stage.assistant.turns.last)
        #expect(own.done == [.init(name: "1쪽 읽기"), .init(name: "'예산' 찾기", times: 2)] && own.step == "추론하는 중", "\(own)")
        let shown = { stage.panel.descendants(StepList.self).last { !$0.isHiddenOrHasHiddenAncestor }?.descendants(Label.self).map(\.stringValue) }
        #expect(shown() == ["1쪽 읽기", "'예산' 찾기 2번"])
        stage.panel.descendants(WorkingLine.self).last?.since = Date(timeIntervalSinceNow: -75)
        try Screen.shoot(stage.window.workspace, "assist-working")
        #expect(Screen.faults(in: stage.panel).isEmpty, "\(Screen.faults(in: stage.panel))")
        stage.touch("go")
        stage.finish()
        #expect(shown() == nil)
    }

    private func shown<T: NSView>(_ stage: Stage, _ type: T.Type) -> [T] { turn(stage)?.descendants(type).filter { !$0.isHiddenOrHasHiddenAncestor } ?? [] }
    private func peeks(_ stage: Stage) -> [ToolButton] { shown(stage, ToolButton.self).filter { $0.title == "추론 보기" } }

    @Test("보내 온 추론은 펼쳐 볼 수 있고, 펼쳐 둔 것은 답이 끝나도 남는다. 남기지도 읽어 주지도 않는다")
    func thoughts() throws {
        let long = (1...40).map { "Line \($0) of what it is weighing." }.joined(separator: " ")
        let stage = try open("think First, the total.\ncall read {}\nthink \(long)\nsay 먼저 봅니다\ntouch said\nwait go\ncall read {}\nsay 120억 원입니다")
        let file = FileManager.default.temporaryDirectory.appending(path: "\(UUID().uuidString).hwpx")
        defer { try? FileManager.default.removeItem(at: file) }
        stage.send("얼마야?")
        stage.wait("추론이 오지 않는다") { stage.has("said") && stage.assistant.turns.last?.thought.hasSuffix("weighing.") == true }
        stage.panel.layoutSubtreeIfNeeded()
        #expect(stage.assistant.turns.last?.thought == "First, the total.\n\n" + long, "온 그대로이고 새 추론은 새 문단이다")
        // 일하는 동안에는 일하는 줄의 끝에 단추 하나가 있고, 누르기 전에는 접혀 있다.
        #expect(peeks(stage).count == 1 && shown(stage, WorkingLine.self).count == 1 && shown(stage, ThoughtView.self).isEmpty)
        try #require(peeks(stage).first).sendAction(peeks(stage)[0].action, to: peeks(stage)[0].target)
        stage.panel.layoutSubtreeIfNeeded()
        let view = try #require(shown(stage, ThoughtView.self).first)
        #expect(view.source.hasPrefix("First") && view.frame.height == 168, "길면 안에서 굴린다: \(view.frame.height)")
        #expect(view.descendant(NSScrollView.self).map { $0.contentView.bounds.maxY >= $0.documentView!.frame.height - 6 } == true, "끝을 따라간다")
        try Screen.shoot(stage.window.workspace, "assist-thought-working")
        let place = view.convert(view.bounds, to: stage.panel).origin
        stage.touch("go")
        stage.finish()
        stage.panel.layoutSubtreeIfNeeded()
        #expect(!view.isHiddenOrHasHiddenAncestor && peeks(stage).count == 1 && shown(stage, WorkingLine.self).isEmpty, "\(place)")
        try Screen.shoot(stage.window.workspace, "assist-thought-done")
        #expect(Screen.faults(in: stage.panel).isEmpty, "\(Screen.faults(in: stage.panel))")
        #expect(Assistant.spoken(stage.assistant.turns.last)?.contains("weighing") == false)
        let kept = AssistRecord.Turn(ask: "", chips: [], answer: "", facts: nil, changed: 0, trouble: nil)
        #expect(!Mirror(reflecting: kept).children.contains { $0.label == "thought" })
    }

    @Test("추론은 온 글자 그대로이고, 더 와도 고른 글이 풀리지 않으며, 접어 둔 동안에는 배치하지 않는다")
    func thoughtText() throws {
        let view = ThoughtView()
        view.frame = CGRect(x: 0, y: 0, width: 308, height: 10)
        view.show("  - first\n")
        let text = try #require(view.descendant(NSTextView.self))
        #expect(text.string.isEmpty, "접어 둔 동안에는 받아 두기만 한다")
        view.isHidden = false
        #expect(text.string == "  - first\n")
        text.setSelectedRange(NSRange(location: 4, length: 5))
        view.show("  - first\n  - second")
        #expect(text.string == "  - first\n  - second" && text.selectedRange() == NSRange(location: 4, length: 5))
        // 다 온 긴 것을 처음 펼치면 첫머리부터 보인다.
        let whole = ThoughtView()
        whole.frame = CGRect(x: 0, y: 0, width: 308, height: 10)
        whole.show(String(repeating: "What it was weighing. ", count: 300))
        whole.isHidden = false
        #expect(whole.descendant(NSScrollView.self)?.contentView.bounds.minY == 0)
        // 긴 추론에 조각이 이어 와도 화면을 붙들지 않는다.
        view.isHidden = true
        var long = String(repeating: "What it is weighing now. ", count: 3000)
        let clock = ContinuousClock()
        #expect(clock.measure { for _ in 0..<200 { long += "more "; view.show(long) } } < .milliseconds(100))
    }

    @Test("펼친 추론에 Tab으로 들어가고, 답이 끝나면 초점이 옮겨 간 단추를 따라간다")
    func thoughtFocus() throws {
        let stage = try open("think weighing\ntouch said\nwait go\nsay 네")
        stage.send("봐 줘")
        stage.wait("추론이 오지 않는다") { stage.has("said") && !peeks(stage).isEmpty }
        let peek = peeks(stage)[0]
        stage.window.window?.makeFirstResponder(peek)
        #expect(peek.cell?.isAccessibilityExpanded() == false)
        peek.sendAction(peek.action, to: peek.target)
        #expect(peek.cell?.isAccessibilityExpanded() == true)
        #expect((peek.nextKeyView as? NSTextView)?.isDescendant(of: try #require(shown(stage, ThoughtView.self).first)) == true, "\(String(describing: peek.nextKeyView))")
        stage.touch("go")
        stage.finish()
        #expect(focus(stage) === peeks(stage).first && peeks(stage).first !== peek)
    }

    @Test("추론이 오지 않으면 펼치는 단추도 그 줄도 없다")
    func noThoughts() throws {
        let stage = try open("call read {}\ntouch read\nwait go\nsay 네")
        stage.send("봐 줘")
        stage.wait("읽지 않는다") { stage.has("read") && stage.assistant.turns.last?.done.isEmpty == false }
        #expect(peeks(stage).isEmpty && shown(stage, WorkingLine.self).count == 1)
        stage.touch("go")
        stage.finish()
        #expect(peeks(stage).isEmpty && shown(stage, ThoughtView.self).isEmpty)
    }

    private func key(_ text: String, _ code: UInt16) throws -> NSEvent {
        try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))
    }

    nonisolated private static let edit = #"call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p8", "text": "효과"}}]}"#
    /// 거절되는 고침과, 되지만 달라지는 것이 없는 고침
    nonisolated private static let refused = #"call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p99", "text": "효과"}}]}"#
    nonisolated private static let same = #"call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p8", "text": "기대 효과"}}]}"#

    private func said(_ stage: Stage) -> Prose? { shown(stage, Prose.self).first }
    /// 화면에 보이는 글들. 위에서 아래로
    private func lines(_ stage: Stage) -> [String] {
        stage.panel.layoutSubtreeIfNeeded()
        let all = shown(stage, NSView.self).compactMap { view in ((view as? Prose)?.string ?? ((view as? Label)?.isDescendant(of: turn(stage)!) == true ? (view as? Label)?.stringValue : nil)).map { (view.convert(view.bounds, to: nil).maxY, $0) } }
        return all.sorted { $0.0 > $1.0 }.map(\.1)
    }

    @Test("하는 중인 말은 옅게 보이고, 도구를 부르면 마친 일에 한 줄로 남고, 다 답하면 제자리에서 답이 된다")
    func provisional() throws {
        let stage = try open("say **표**부터 봅니다 [s1/p8]\ntouch first\nwait one\ncall read {}\nsay 120억 원입니다\ntouch second\nwait two")
        stage.send("얼마야?")
        stage.wait("말이 오지 않는다") { stage.has("first") && said(stage)?.string == "표부터 봅니다 1쪽" }
        let quiet = { said(stage).map { $0.isQuiet && $0.layoutManager?.temporaryAttribute(.foregroundColor, atCharacterIndex: 0, effectiveRange: nil) as? NSColor == Palette.secondaryText } }
        #expect(quiet() == true && shown(stage, WorkingLine.self).count == 1, "일하는 줄은 그 위에 그대로 있다")
        stage.touch("one")
        stage.wait("다음 말이 오지 않는다") { stage.has("second") && said(stage)?.string == "120억 원입니다" }
        #expect(shown(stage, StepList.self).first?.descendants(Label.self).map(\.stringValue) == ["표부터 봅니다 1쪽", "문서 읽기"])
        try Screen.shoot(stage.window.workspace, "assist-words-working")
        stage.touch("two")
        stage.finish()
        #expect(said(stage)?.string == "120억 원입니다" && said(stage)?.isQuiet == false)
        // 검토 모드에서는 AI가 고쳤다고 할 수도 있으므로 문서가 그대로라고 먼저 말한다.
        #expect(lines(stage).suffix(2) == [AssistTurn.unchanged, "120억 원입니다"], "\(lines(stage))")
        try Screen.shoot(stage.window.workspace, "assist-words-done")
    }

    /// (모드, 대본, 남는 답, 문서가 그대로라고 말하는가)
    @Test("어떻게 끝나도 문서와 다른 말이 답으로 남지 않는다", arguments: [
        ("ask", "say 네", "네", false),
        ("review", "say 고쳤습니다", "고쳤습니다", true),
        ("auto", "say 확인합니다\ncall read {}", "확인합니다", true),
        ("ask", "\(edit)\nsay 이렇게 고치면 됩니다", "이렇게 고치면 됩니다", true),
        ("review", "say 고쳤습니다\n\(refused)", "", true),
        ("review", "\(refused)\nsay 고쳤습니다\n\(refused)\nsay 그 문단이 없습니다", "그 문단이 없습니다", true),
        ("review", "say 봅니다\n\(same)\nsay 이미 그렇습니다", "이미 그렇습니다", true),
        // 고치기 뒤의 말 다음에 다시 읽고 말없이 끝났다. 마지막 말이 답이다.
        ("review", "say 봅니다\n\(refused)\nsay 손으로 고치셔야 합니다\ncall read {}", "손으로 고치셔야 합니다", true),
        ("auto", "\(refused)\nsay 고쳤습니다\n\(refused)\ncall read {}", "", true),
    ])
    func endings(_ mode: String, _ script: String, _ answer: String, _ isUnchanged: Bool) throws {
        let stage = try open(script)
        stage.assistant.mode = try #require(Assistant.Mode(rawValue: mode))
        let before = stage.bench.session.recorded
        stage.send("고쳐")
        stage.finish()
        let own = try #require(stage.assistant.turns.last)
        #expect(own.answer == answer && (own.facts == AssistTurn.unchanged) == isUnchanged && own.facts != "" && own.state == .done, "\(own)")
        #expect(lines(stage).suffix(isUnchanged && !answer.isEmpty ? 2 : 1) == [isUnchanged ? AssistTurn.unchanged : nil, answer.isEmpty ? nil : answer].compactMap { $0 }, "\(lines(stage))")
        #expect(stage.bench.session.recorded == before)
        #expect(Assistant.spoken(own) == [isUnchanged ? AssistTurn.unchanged : nil, answer.isEmpty ? nil : "두컴 AI가 답했습니다"].compactMap { $0 }.joined(separator: ". "))
    }

    /// (사실, 까닭, 답, 다음 AI에게 가는 답)
    @Test("지난 대화를 이어 가면 그때의 사실도 함께 간다", arguments: [
        (nil, nil, "네", "네"), ("쪽수는 그대로입니다", nil, "고쳤습니다", "고쳤습니다"), (AssistTurn.unchanged, nil, "고쳤습니다", "(문서는 변경되지 않았습니다) 고쳤습니다"),
        (AssistTurn.unchanged, nil, "", "(문서는 변경되지 않았습니다)"), (nil, "여기서 멈췄습니다", "고치겠습니다", "(여기서 멈췄습니다) 고치겠습니다"),
        // 0.5.0까지 남긴 대화의 말도 같은 뜻이다.
        ("문서는 바뀌지 않았습니다", nil, "고쳤습니다", "(문서는 변경되지 않았습니다) 고쳤습니다"),
    ] as [(String?, String?, String, String)])
    func recalled(_ facts: String?, _ trouble: String?, _ answer: String, _ expected: String) {
        #expect(AssistRecord.Turn(ask: "고쳐", answer: answer, facts: facts, trouble: trouble).recalled == expected)
    }

    @Test("고치기를 부른 뒤의 말은 문서에 들어갈 때까지 보이지 않고, 들어가면 답이 된다")
    func afterEdit() throws {
        let stage = try open("say 줄이겠습니다\n\(Self.edit)\nsay 고쳤습니다\ntouch said\nwait go")
        stage.send("고쳐")
        stage.wait("답이 오지 않는다") { stage.has("said") && stage.assistant.turns.last?.answer == "고쳤습니다" }
        // 도중에 모드를 바꿔도 같다.
        stage.assistant.mode = .ask
        #expect(said(stage) == nil && !lines(stage).contains("고쳤습니다"), "\(lines(stage))")
        stage.touch("go")
        stage.finish()
        #expect(said(stage)?.string == "고쳤습니다" && said(stage)?.isQuiet == false && text(stage, "s1/p8") == "효과")
        #expect(shown(stage, Label.self).contains { $0.stringValue == stage.assistant.turns.last?.facts } && stage.assistant.turns.last?.facts != AssistTurn.unchanged)
    }

    /// (대본, 남는 말)
    @Test("멈추거나 끊기면 고치기를 부르기 전의 말만 옅게 남는다", arguments: [
        ("say 표를 봅니다\ntouch said\nhang", "표를 봅니다"), ("say 표를 봅니다\n\(edit)\nsay 고쳤습니다\ntouch said\nhang", "표를 봅니다"), ("\(edit)\nsay 고쳤습니다\ntouch said\nhang", ""),
        ("say 표를 봅니다\n\(edit)\nsay 고쳤습니다\ntouch said\nsleep 0.2\ndie Error: usage limit reached", "표를 봅니다"),
    ])
    func cutShort(_ script: String, _ left: String) throws {
        let stage = try open(script)
        stage.send("고쳐")
        stage.wait("말이 오지 않는다") { stage.has("said") && stage.assistant.turns.last?.answer.isEmpty == false || !stage.assistant.isWorking }
        if stage.assistant.isWorking, script.hasSuffix("hang") { stage.assistant.stop() }
        stage.finish()
        let own = try #require(stage.assistant.turns.last)
        #expect(own.answer == left && own.state != .done && (said(stage)?.string ?? "") == left, "\(own)")
        if !left.isEmpty { #expect(said(stage)?.isQuiet == true && lines(stage).firstIndex(of: left)! < lines(stage).count - 1, "까닭은 그 아래에 있다: \(lines(stage))") }
    }

    @Test("고친 것이 부딪히면 고쳤다는 말이 남지 않는다")
    func clashedWords() throws {
        let stage = try open("say 줄이겠습니다\n\(Self.edit)\nsay 고쳤습니다\ntouch said\nwait go")
        stage.send("고쳐")
        stage.wait("답이 오지 않는다") { stage.has("said") }
        try stage.bench.session.select(from: "s1/p8@0", to: "s1/p8@0")
        try stage.bench.session.type("큰 ", at: 0)
        stage.touch("go")
        stage.finish()
        #expect(stage.assistant.turns.last?.answer == "" && said(stage) == nil && !lines(stage).contains("고쳤습니다"))
    }

    /// (대본, 넣은 뒤에도 남는 말)
    @Test("AI가 읽은 뒤에 고친 곳은 답 아래에 쪽 번호로 알리고, 누르면 그곳으로 간다", arguments: ["say 네", "\(edit)\nsay 줄였습니다"])
    func outdated(_ script: String) throws {
        let stage = try open("\(script)\ntouch said\nwait go\n---\nsay 네")
        stage.send("봐 줘")
        stage.wait("답이 오지 않는다") { stage.has("said") }
        for at in ["s1/p5@0", "s1/p1@0"] {
            try stage.bench.session.select(from: at, to: at)
            try stage.bench.session.type("또 ", at: 0)
        }
        stage.touch("go")
        stage.finish()
        let own = try #require(stage.assistant.turns.last)
        #expect(own.state == .done && own.outdated?.said == "AI가 읽은 후 편집한 곳이 2곳 있습니다" && own.outdated?.settled == "AI가 읽은 후 편집한 곳이 2곳 있습니다 · 1쪽", "\(own)")
        #expect(lines(stage).last(where: { $0.hasPrefix("AI가") }) == own.outdated?.settled, "\(lines(stage))")
        #expect(Assistant.spoken(own)?.hasSuffix("AI가 읽은 후 편집한 곳이 2곳 있습니다") == true)
        let line = try #require(shown(stage, Prose.self).last)
        var gone: [String] = []
        line.onPlace = { gone.append($0) }
        let link = try #require(line.textStorage?.attribute(.link, at: line.string.utf16.count - 1, effectiveRange: nil))
        _ = line.textView(line, clickedOnLink: link, at: 0)
        #expect(gone == ["s1/p1"])
        try Screen.shoot(stage.window.workspace, "assist-outdated-\(script == "say 네" ? "ask" : "edit")")
        // 그사이 고치지 않았으면 그 줄이 없다.
        stage.send("또")
        stage.finish()
        #expect(stage.assistant.turns.last?.outdated == nil)
    }

    @Test("한글을 조합하다 손을 떼면 확정하고 넣는다")
    func composes() throws {
        let stage = try open(#"call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p8", "text": "효과"}}]}"# + "\ntouch edited\nwait typed\nsay 네")
        stage.send("고쳐")
        stage.wait("고치지 않는다") { stage.has("edited") }
        try stage.bench.session.select(from: "s1/p5@0", to: "s1/p5@0")
        stage.window.window?.makeFirstResponder(stage.bench.page)
        stage.bench.page.setMarkedText("하", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        stage.window.lastTyped = ProcessInfo.processInfo.systemUptime
        stage.touch("typed")
        stage.finish()
        #expect(text(stage, "s1/p5").hasPrefix("하지금까지는") && text(stage, "s1/p8") == "효과")
    }

    @Test("둘째 부탁은 제가 한 일만 말하고, 확인할 곳은 앞의 것까지 카드 하나에 있다. 대화를 새로 시작해도 다룰 수 있다")
    func tellsOnlyItsOwn() throws {
        let stage = try open(Self.edits + "\n---\n" + #"call edit {"ops": [{"do": "text.rewrite", "with": {"at": "s1/p1", "text": "2026년 추진 계획"}}]}"# + "\nsay 제목을 고쳤습니다.")
        stage.send("하나")
        stage.finish()
        stage.send("둘")
        stage.finish()
        #expect(stage.assistant.turns.last?.changed == 1 && stage.assistant.turns.last?.facts?.contains("숫자") == true && stage.assistant.turns.last?.facts?.contains("5678") == false, "\(stage.assistant.turns)")
        #expect(stage.assistant.report?.spots.count == 5)
        stage.assistant.startOver()
        stage.bench.settle()
        let card = try #require(stage.panel.descendants(ChangeCard.self).first { !$0.isHiddenOrHasHiddenAncestor })
        #expect(card.descendants(ChangeRow.self).count == 5 && !stage.assistant.hasTalk && !stage.panel.composer.isHidden)
        // 되돌렸다가 다시 실행해도 돌아온다.
        stage.window.perform("edit.undo")
        stage.bench.settle()
        #expect(stage.assistant.report?.spots.count == 4)
        stage.window.perform("edit.redo")
        stage.bench.settle()
        #expect(stage.assistant.report?.spots.count == 5)
        stage.assistant.accept(nil)
        #expect(stage.assistant.turns.isEmpty)
    }

    @Test("다시 하기는 그때 고른 글만 고친다. 그 글이 없어졌으면 넓히지 않고 다시 고르게 한다")
    func retries() throws {
        let stage = try open("die Error: overloaded\n---\ndie Error: overloaded\n---\nsay 네")
        try stage.bench.session.select(from: "s1/p5@0", to: "s1/p5@3")
        stage.bench.page.refresh()
        stage.bench.settle()
        stage.send("다듬어")
        // 고른 글은 자료가 아니다. 문구로 가리므로, 만드는 말과 0.5.0까지 저장된 말을 모두 알아보아야 지난 대화를 이을 때 붙인 파일로 가지 않는다.
        #expect(stage.assistant.turns.last?.chips.first.map(Assistant.isChoice) == true && Assistant.isChoice("고른 글 2문단") && !Assistant.isChoice("선택한 글.hwpx"))
        stage.finish()
        // 그사이 앞에 문단이 끼고 다른 글을 골랐다.
        try stage.bench.session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": "새 줄\n"])])
        try stage.bench.session.select(from: "s1/p2@0", to: "s1/p2@2")
        stage.bench.page.refresh(contentChanged: true)
        stage.assistant.again()
        stage.finish()
        let asks = stage.read("asks").split(separator: "\n")
        #expect(asks.count == 2 && asks.last?.contains("s1/p6") == true && asks.last?.contains("이 문단들만 고칠 수 있다") == true, "\(asks.last ?? "")")
        try stage.bench.session.run([EngineOperation("para.delete", ["from": "s1/p6", "to": "s1/p6"])])
        stage.bench.page.refresh(contentChanged: true)
        stage.assistant.again()
        #expect(!stage.assistant.isWorking && stage.read("asks").split(separator: "\n").count == 2)
        guard case .failed(let own)? = stage.assistant.turns.last?.state else { return #expect(Bool(false)) }
        #expect(own.told.contains("다시 선택한 후"))
    }

    @Test("암호 문서는 문서를 떼어도, 앞의 말이 다른 회사로 가기 전에 다시 묻는다")
    func locksHistory() throws {
        let stage = try open("say 네\n---\nsay 네", statuses: [.signedIn, .signedIn])
        try stage.bench.session.setPassword(["k", "7", "x"].joined())
        stage.send("하나")
        stage.assistant.answerLock(true)
        stage.finish()
        stage.window.preferences.assistAgent = "codex"
        stage.assistant.dropSight()
        #expect(stage.assistant.sight == .nothing)
        stage.send("둘")
        #expect(stage.assistant.asking == "둘" && !stage.assistant.isWorking)
    }

    @Test("적던 글의 되돌리기는 칸의 것이고, 적은 것이 없으면 문서의 것이다")
    func undoes() throws {
        let stage = try open(Self.edits)
        let input = stage.panel.composer.input
        #expect(focus(stage) === input)
        let recorded = stage.bench.session.recorded
        input.insertText("부탁", replacementRange: NSRange(location: NSNotFound, length: 0))
        stage.window.perform("edit.undo")
        #expect(input.string.isEmpty && stage.bench.session.recorded == recorded && stage.bench.session.state?.canRedo == false, "문서는 그대로다")
        stage.send("고쳐")
        stage.finish()
        stage.bench.settle()
        // 부탁한 뒤 초점은 칸에 남아 있다. 바로 ⌘Z를 누르면 고친 것이 돌아간다.
        #expect(focus(stage) === input)
        stage.window.perform("edit.undo")
        #expect(stage.assistant.report == nil && text(stage, "s1/p5").contains("English"))
    }

    @Test("누른 단추가 사라져도 초점은 적는 칸에 있고, 카드의 단추에 Tab으로 닿는다")
    func holdsFocus() throws {
        let stage = try open(Self.edits + "\n---\nsay 네")
        let input = stage.panel.composer.input
        let row = try #require(stage.panel.descendants(IdeaRow.self).first)
        stage.window.window?.makeFirstResponder(row)
        _ = row.accessibilityPerformPress()
        #expect(focus(stage) === input, "할 일을 누르면 그 줄이 사라진다")
        stage.finish()
        let close = try #require(stage.panel.composer.descendants(CloseMark.self).first)
        stage.window.window?.makeFirstResponder(close)
        close.press()
        #expect(focus(stage) === input)
        stage.panel.open(stage.assistant.report?.spots.first)
        stage.bench.settle()
        let card = try #require(stage.panel.descendants(ChangeCard.self).first { !$0.isHiddenOrHasHiddenAncestor })
        let opened = try #require(card.descendants(ChangeRow.self).first)
        stage.window.window?.makeFirstResponder(opened)
        #expect((opened.nextKeyView as? PillButton)?.title == "수락" && (opened.nextKeyView?.nextKeyView as? PillButton)?.title == "되돌리기")
        #expect(opened.accessibilityLabel()?.contains("이전: ") == true && opened.accessibilityLabel()?.contains("1234") == true, "\(opened.accessibilityLabel() ?? "")")
        let all = try #require(stage.panel.descendants(PillButton.self).first { $0.title == "모두 수락" && !$0.isHiddenOrHasHiddenAncestor })
        stage.window.window?.makeFirstResponder(all)
        all.press()
        #expect(focus(stage) === input)
    }

    @Test("AI를 찾는 동안 열었으면, 찾은 뒤에 초점이 적는 칸으로 온다")
    func waitsToFocus() throws {
        let stage = try open("say 네", statuses: [])
        #expect(stage.panel.composer.isHidden)
        stage.window.window?.makeFirstResponder(stage.panel.descendants(ToolButton.self).first { $0.title == "더 보기" })
        stage.panel.takeFocus()
        AssistCenter.shared.pretend(AssistAgents(path: "/usr/bin", agents: [AssistAgent(kind: "claude", program: "/usr/bin/true", status: .signedIn, plan: nil, login: "")]))
        #expect(!stage.panel.composer.isHidden && focus(stage) === stage.panel.composer.input)
    }

    @Test("고친 곳이 많으면 답의 첫머리를 보이고, 고른 줄은 보이게 굴린다")
    func scrolls() throws {
        let rows = (1...40).map { "{\"do\": \"text.insert\", \"with\": {\"at\": \"s1/p\($0)@0\", \"text\": \"\($0) \"}}" }.joined(separator: ", ")
        let session = try EngineSession(newDocument: "hwpx")
        try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string((1...40).map { "\($0)번 문단" }.joined(separator: "\n"))])])
        let stage = try open("call edit {\"ops\": [\(rows)]}\nsay 마흔 곳을 고쳤습니다.", session, size: CGSize(width: 1200, height: 640))
        stage.send("번호를 붙여 줘")
        stage.finish()
        stage.bench.settle()
        let prose = try #require(turn(stage)?.descendant(Prose.self))
        #expect(!prose.visibleRect.isEmpty, "AI의 말이 위로 사라졌다")
        let spots = try #require(stage.assistant.report?.spots)
        for index in [0, 20, 39] {
            stage.panel.open(spots[index])
            stage.bench.settle()
            let row = try #require(turn(stage)?.card.row(spots[index].id))
            #expect(row.visibleRect.height >= row.bounds.height - 1, "\(index + 1)번 줄이 보이지 않는다: \(row.visibleRect) / \(row.bounds)")
        }
    }
}

/// 터미널의 `doocom … --open`. 명령은 진짜고, 앱이 하는 일도 진짜다.
@MainActor
@Suite(.serialized)
struct TerminalDoorTests {
    private let home: URL
    private let door: TerminalDoor
    private let bench: Bench
    /// 창은 문서를 붙들지 않고, 시험이 끝난 뒤에도 미뤄 둔 화면 고치기가 문서를 묻는다.
    private static var documents: [NSDocument] = []

    init() throws {
        home = try temporaryFolder()
        door = try TerminalDoor(folder: home.appending(path: "Library/Application Support/\(Brand.current.bundleId)/Assistant"))
        bench = Bench(try Report.make())
        bench.window.preferences.assistIsOn = true
        let document = NSDocument()
        Self.documents.append(document)
        document.fileURL = home.appending(path: "보고서.hwpx")
        document.addWindowController(bench.window)
        let window = bench.window
        TerminalDoor.windows = { [window] }
    }

    /// `doocom`을 부르고 답을 기다린다. 기다리는 동안 앱의 실행 고리가 돈다.
    private func call(_ arguments: [String], _ input: String = "") throws -> (code: Int32, answer: JSONValue) {
        let (process, output, given) = (Process(), Pipe(), Pipe())
        (process.executableURL, process.arguments, process.environment) = (AssistCenter.helper, arguments, ["HOME": home.path])
        (process.standardOutput, process.standardInput) = (output, given)
        try process.run()
        given.fileHandleForWriting.write(Data(input.utf8))
        try given.fileHandleForWriting.close()
        let end = Date(timeIntervalSinceNow: 20)
        while process.isRunning, Date() < end { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02)) }
        try #require(!process.isRunning, "답이 오지 않는다")
        return (process.terminationStatus, JSONValue(parsing: String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)))
    }

    private func text(_ at: String) -> String { bench.session.paragraphs(from: at, limit: 1).first?.text ?? "" }

    @Test("열린 문서를 읽고 고치면 확인할 곳으로 표시되고, 손을 뗄 때까지 넣지 않는다")
    func edits() throws {
        let (code, own) = try call(["inspect", "--open"])
        #expect(code == 0 && own["pages"]?.number == 1)
        let rev = try #require(own["rev"]?.string)
        let script = JSONValue.object(["rev": .string(rev), "ops": [["do": "text.rewrite", "with": ["at": "s1/p8", "text": "효과"]]]]).text
        bench.window.lastTyped = ProcessInfo.processInfo.systemUptime
        let start = Date()
        let (done, result) = try call(["run", "--open", "보고서.hwpx", "--script", "-"], script)
        #expect(done == 0 && result["saved"] == .null && Date().timeIntervalSince(start) > 0.8, "\(result)")
        #expect(text("s1/p8") == "효과")
        bench.settle()
        let assistant = try #require(bench.window.assistant)
        #expect(assistant.report?.spots.count == 1 && assistant.turns.last?.isLeftover == true, "판에서 확인할 수 있다")
        #expect(bench.window.workspace.status.descendants(ToolButton.self).contains { $0.title == "확인할 곳 1" })
        bench.window.perform("edit.undo")
        #expect(text("s1/p8") == "기대 효과")
    }

    @Test("확장자 없이 불러도 찾고, 그렇게 부를 이름이 둘이면 경로를 묻는다")
    func stems() throws {
        let (code, told) = try call(["inspect", "--open", "보고서"])
        #expect(code == 0 && told["pages"]?.number == 1, "\(told)")
        let other = Bench(try Report.make())
        let document = NSDocument()
        Self.documents.append(document)
        document.fileURL = home.appending(path: "보고서.hwp")
        document.addWindowController(other.window)
        let windows = [bench.window, other.window]
        TerminalDoor.windows = { windows }
        let (both, why) = try call(["inspect", "--open", "보고서"])
        #expect(both == 2 && why["error"]?["message"]?.string?.contains("경로로 적는다") == true, "\(why)")
        #expect(try call(["inspect", "--open", "보고서.hwp"]).code == 0, "온전한 이름은 하나를 가리킨다")
    }

    @Test("암호 문서는 이름만 보이고, 그 창에서 허용해야 읽는다. 초점은 그대로다")
    func asks() throws {
        try bench.session.setPassword(["k", "7", "x"].joined())
        let before = bench.window.window?.firstResponder
        let (code, told) = try call(["inspect", "--open", "보고서.hwpx"])
        #expect(code == 3 && told["error"]?["message"]?.string?.contains("허락") == true, "\(told)")
        bench.settle()
        let panel = try #require(bench.window.workspace.assist)
        #expect(!panel.isHidden && bench.window.window?.firstResponder === before)
        try Screen.shoot(bench.window.workspace, "assist-terminal")
        #expect(Screen.faults(in: panel).isEmpty, "\(Screen.faults(in: panel))")
        try #require(panel.descendants(PillButton.self).first { $0.title == "허용" }).press()
        #expect(try call(["inspect", "--open", "보고서.hwpx"]).code == 0)
        // 다른 이름은 열린 것을 알려 준다.
        let (wrong, names) = try call(["inspect", "--open", "없는.hwp"])
        #expect(wrong == 2 && names["error"]?["message"]?.string?.contains("보고서.hwpx") == true)
        door.close()
        #expect(try call(["inspect", "--open"]).code == 1)
    }
}

/// 이 Mac에 보관하는 지난 대화
@MainActor
@Suite(.serialized)
struct AssistRecordTests {
    private let folder: URL
    private let records: AssistRecords

    init() throws {
        folder = try temporaryFolder()
        records = AssistRecords(folder: folder.appending(path: "Records"))
    }

    private func record(_ ask: String, _ file: String, _ minutes: Double = 0) -> AssistRecord { AssistRecord(file: file, changed: Date(timeIntervalSince1970: minutes * 60), turns: [.init(ask: ask, answer: "답")]) }
    private var files: [URL] { (try? FileManager.default.contentsOfDirectory(at: folder.appending(path: "Records"), includingPropertiesForKeys: nil)) ?? [] }

    @Test("이 사용자만 읽을 수 있게 남기고, 다시 켜도 문서마다 새것부터 보인다. 200개가 넘으면 오래된 것부터 지운다")
    func stores() throws {
        #expect(records.isEmpty && files.isEmpty)
        for (index, name) in ["하나", "둘", "셋"].enumerated() { try records.put(record(name, index == 1 ? "/문서/나.hwp" : "/문서/가.hwp", Double(index))) }
        let mode = { (url: URL) in try FileManager.default.attributesOfItem(atPath: url.path)[.posixPermissions] as? Int }
        #expect(try mode(folder.appending(path: "Records")) == 0o700 && files.allSatisfy { try mode($0) == 0o600 })
        // 깨진 것은 보이지 않은 채 남지 않는다.
        let broken = folder.appending(path: "Records/깨짐.json")
        try Data("{".utf8).write(to: broken)
        let again = AssistRecords(folder: folder.appending(path: "Records"))
        #expect(again.of(URL(filePath: "/문서/가.hwp")).map(\.title) == ["셋", "하나"] && !FileManager.default.fileExists(atPath: broken.path))
        again.move(from: URL(filePath: "/문서/가.hwp"), to: URL(filePath: "/문서/다.hwp"))
        #expect(again.of(URL(filePath: "/문서/가.hwp")).isEmpty && AssistRecords(folder: folder.appending(path: "Records")).of(URL(filePath: "/문서/다.hwp")).count == 2)
        for index in 0..<AssistRecords.most { try again.put(record("\(index)", "/문서/라.hwp", Double(100 + index))) }
        #expect(files.count == AssistRecords.most && again.of(URL(filePath: "/문서/다.hwp")).isEmpty)
        again.removeAll()
        #expect(files.isEmpty && again.isEmpty)
    }

    private func write(_ document: HancomDocument, to url: URL, _ operation: NSDocument.SaveOperationType = .saveOperation) throws {
        var failure: Error?
        document.save(to: url, ofType: DocumentController.type, for: operation) { failure = $0 }
        try failure.map { throw $0 }
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
    }

    @Test("이름을 바꾸면 따라가고, 다른 이름으로 저장하면 앞의 것은 그 파일에 남고, 암호를 걸면 지운다")
    func follows() throws {
        let shared = AssistCenter.shared
        defer { AssistCenter.shared = shared }
        AssistCenter.shared = AssistCenter(folder: folder)
        let records = AssistCenter.shared.records
        let url = folder.appending(path: "보고서.hwpx")
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
        let document = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
        document.recovery = nil
        document.makeWindowControllers()
        defer { document.close() }
        try records.put(record("요약", AssistRecords.path(url)))
        let (renamed, other) = (folder.appending(path: "새 이름.hwpx"), folder.appending(path: "다른 이름.hwpx"))
        // 기다리는 동안 다른 묶음이 `shared`를 바꾸지 않게, 양보하지 않고 돈다.
        document.move(to: renamed) { _ in }
        for _ in 0..<200 where records.of(renamed).isEmpty { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) }
        #expect(records.of(renamed).map(\.title) == ["요약"] && records.of(url).isEmpty)
        try write(document, to: other, .saveAsOperation)
        #expect(records.of(renamed).count == 1 && records.of(other).isEmpty)
        try records.put(record("또", AssistRecords.path(other)))
        let window = try #require(document.windowControllers.first as? DocumentWindowController)
        try window.session.setPassword(["k", "7", "x"].joined())
        try write(document, to: other)
        #expect(records.of(other).isEmpty && records.of(renamed).count == 1)
        // 풀기로 했어도 저장하기 전까지 디스크의 파일은 잠겨 있다.
        try window.session.setPassword(nil)
        #expect(window.isLocked)
        try write(document, to: other)
        #expect(!window.isLocked)
    }

    @Test("앱 밖에서 옮긴 문서도 대화가 따라가고, 밖에서 암호를 건 문서는 열 때 지운다. 옛 기록에는 표가 없어도 읽는다")
    func movedOutside() throws {
        let shared = AssistCenter.shared
        defer { AssistCenter.shared = shared }
        AssistCenter.shared = AssistCenter(folder: folder)
        let records = AssistCenter.shared.records
        let (old, new) = (folder.appending(path: "가.hwpx"), folder.appending(path: "옮긴 곳/나.hwpx"))
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: old)
        let one = record("요약", AssistRecords.path(old))
        try records.put(one)
        try FileManager.default.createDirectory(at: new.deletingLastPathComponent(), withIntermediateDirectories: true)
        try FileManager.default.moveItem(at: old, to: new)
        // 저장하면 파일이 새것이 된다. 그 뒤에 옮겨도 찾는다.
        let kept = try #require(records[one.id])
        #expect(records.document(of: kept).map(AssistRecords.path) == AssistRecords.path(new) && records.of(new).count == 1)
        let data = try Data(contentsOf: new)
        try FileManager.default.removeItem(at: new)
        try data.write(to: new)
        records.remark(new)
        try FileManager.default.moveItem(at: new, to: old)
        let document = try HancomDocument(contentsOf: old, ofType: DocumentController.type)
        #expect(records.of(old).map(\.title) == ["요약"] && records.of(new).isEmpty, "여는 것만으로 따라온다")
        document.close()
        // 밖에서 암호를 걸었다. 암호를 모르고 그만두어도 지운다.
        try FileManager.default.removeItem(at: old)
        try FileManager.default.copyItem(at: fixture("locked.hwpx"), to: old)
        let ask = HancomDocument.askPassword
        HancomDocument.askPassword = { _, _ in nil }
        #expect(throws: (any Error).self) { try HancomDocument(contentsOf: old, ofType: DocumentController.type) }
        HancomDocument.askPassword = ask
        #expect(records.isEmpty)
        try records.put(one)
        try FileManager.default.removeItem(at: old)
        #expect(records.document(of: try #require(records[one.id])) == nil && records.count == 1)
        let json = #"{"id":"\#(UUID().uuidString)","file":"/문서/옛것.hwp","changed":0,"turns":[{"ask":"옛것","chips":[],"answer":"답","changed":0}]}"#
        try json.write(to: folder.appending(path: "Records/\(UUID().uuidString).json"), atomically: true, encoding: .utf8)
        #expect(AssistRecords(folder: folder.appending(path: "Records")).count == 2)
    }

    @Test("0.4.0에서 남긴 대화도 문서를 한 번 열면 그 뒤로는 앱 밖에서 옮겨도 따라간다")
    func marksOld() throws {
        let shared = AssistCenter.shared
        defer { AssistCenter.shared = shared }
        let (old, new) = (folder.appending(path: "가.hwpx"), folder.appending(path: "나.hwpx"))
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: old)
        // 0.4.0이 적은 꼴이다. 표가 없다.
        let (id, talks) = (UUID(), folder.appending(path: "Records"))
        try FileManager.default.createDirectory(at: talks, withIntermediateDirectories: true)
        let written = try JSONEncoder().encode(record("요약", AssistRecords.path(old)))
        var plain = try #require(JSONSerialization.jsonObject(with: written) as? [String: Any])
        (plain["id"], plain["bookmark"], plain["node"]) = (id.uuidString, nil, nil)
        try JSONSerialization.data(withJSONObject: plain).write(to: talks.appending(path: "\(id.uuidString).json"))
        AssistCenter.shared = AssistCenter(folder: folder)
        let records = AssistCenter.shared.records
        try #require(records.of(old).count == 1 && records[id]?.node == nil, "\(records.count)")
        try HancomDocument(contentsOf: old, ofType: DocumentController.type).close()
        try FileManager.default.moveItem(at: old, to: new)
        #expect(records.document(of: try #require(records[id])).map(AssistRecords.path) == AssistRecords.path(new))
        #expect(records.of(new).map(\.id) == [id])
    }

    @Test("원본을 옮긴 자리에 다른 파일을 두어도 대화가 섞이지 않는다. 다른 앱이 고쳐 저장한 것은 같은 문서다")
    func reusedPlace() throws {
        let (here, there) = (folder.appending(path: "가.hwpx"), folder.appending(path: "옮긴 것.hwpx"))
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: here)
        let own = record("원본의 대화", AssistRecords.path(here))
        try records.put(own)
        // 다른 앱이 새 파일로 갈아 저장했다.
        try Data(contentsOf: here).write(to: here, options: .atomic)
        records.adopt(here)
        #expect(records.of(here).map(\.title) == ["원본의 대화"])
        records.remark(here)
        try FileManager.default.moveItem(at: here, to: there)
        try FileManager.default.copyItem(at: fixture("equation.hwpx"), to: here)
        records.adopt(here)
        #expect(records.of(here).isEmpty && records.of(there).map(\.title) == ["원본의 대화"])
        // 저마다 대화가 있는 채로 하나를 옮기면 그것만 간다.
        try records.put(record("새 파일의 대화", AssistRecords.path(here)))
        let last = folder.appending(path: "마지막.hwpx")
        try FileManager.default.moveItem(at: here, to: last)
        records.move(from: here, to: last)
        #expect(records.of(last).map(\.title) == ["새 파일의 대화"] && records.of(there).count == 1)
        #expect(records.document(of: try #require(records[own.id])).map(AssistRecords.path) == AssistRecords.path(there))
        // 이름이 둘인 파일은 대화한 이름의 것으로 남는다.
        let link = folder.appending(path: "같은 파일.hwpx")
        try FileManager.default.linkItem(at: last, to: link)
        records.adopt(link)
        #expect(records.of(last).count == 1 && records.of(link).isEmpty)
        records.adopt(last)
        try Data(contentsOf: last).write(to: last, options: .atomic)
        records.remark(last)
        records.adopt(last)
        #expect(records.of(last).count == 1 && records.of(link).isEmpty)
    }

    @Test("원본을 옮긴 자리에 암호 문서를 저장해도 옮긴 문서의 대화는 지워지지 않는다")
    func lockedInPlace() throws {
        let shared = AssistCenter.shared
        defer { AssistCenter.shared = shared }
        AssistCenter.shared = AssistCenter(folder: folder)
        let records = AssistCenter.shared.records
        let (here, there) = (folder.appending(path: "가.hwpx"), folder.appending(path: "옮긴 것.hwpx"))
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: here)
        try records.put(record("원본의 대화", AssistRecords.path(here)))
        try FileManager.default.moveItem(at: here, to: there)
        let document = try HancomDocument(newDocument: "hwpx", setup: [])
        document.recovery = nil
        document.makeWindowControllers()
        defer { document.close() }
        try #require(document.session).setPassword(["k", "7", "x"].joined())
        try write(document, to: here, .saveAsOperation)
        #expect(records.of(here).isEmpty && records.of(there).map(\.title) == ["원본의 대화"])
    }

    @Test("폴더에 쓸 수 없어도 지운 대화의 글은 남지 않는다. 폴더를 볼 수 없으면 지웠다고 하지 않는다")
    func erasing() throws {
        let place = folder.appending(path: "Records")
        for name in ["하나", "둘"] { try records.put(record(name, "/문서/가.hwp")) }
        func mode(_ own: Int) throws { try FileManager.default.setAttributes([.posixPermissions: own], ofItemAtPath: place.path) }
        defer { try? mode(0o700) }
        try mode(0o500)
        #expect(records.remove([records.everything[0].id]) && records.count == 1)
        try mode(0o700)
        #expect(files.filter { (try? Data(contentsOf: $0))?.isEmpty == true }.count == 1 && AssistRecords(folder: place).count == 1)
        try mode(0)
        #expect(!records.remove([records.everything[0].id]) && records.count == 1)
        #expect(!records.removeAll())
        try mode(0o700)
        // 하나가 잠겨 있어도 나머지는 지운다.
        for name in ["셋", "넷", "다섯"] { try records.put(record(name, "/문서/가.hwp")) }
        let locked = try #require(files.first { (try? Data(contentsOf: $0))?.isEmpty == false })
        try FileManager.default.setAttributes([.immutable: true], ofItemAtPath: locked.path)
        defer { try? FileManager.default.setAttributes([.immutable: false], ofItemAtPath: locked.path) }
        #expect(!records.removeAll() && records.count == 1)
    }

    @Test("제목과 문서 이름과 요청과 답에서 찾는다. 이 문서의 것이 먼저고, 치는 도중에도 맞는다")
    func finds() throws {
        let finder = RecordFinder()
        func talk(_ ask: String, _ answer: String, _ file: String, _ minutes: Double) -> AssistRecord { AssistRecord(file: file, changed: Date(timeIntervalSince1970: minutes * 60), turns: [.init(ask: ask, answer: answer)]) }
        let all = [
            talk("회의록 정리", "**결론**은 다음과 같습니다.\n\n| 항목 | 값 |\n|---|---|\n| 매출 | 130억 |", "/문서/가.hwp", 5), talk("표에 예산을 넣어 줘", "넣었습니다", "/문서/사업 계획.hwp", 4),
            talk("사진 붙이기", "회의 사진을 넣었습니다. 총예산은 그대로입니다", "/문서/나.hwp", 3), talk("맞춤법", "고칠 것이 없습니다", "/문서/가.hwp", 2),
        ]
        func find(_ query: String) -> [String] { finder.find(query, in: all, here: "/문서/나.hwp").map(\.record.title) }
        #expect(find("") == ["사진 붙이기"] && find("  ") == ["사진 붙이기"])
        #expect(find("회의") == ["사진 붙이기", "회의록 정리"], "이 문서의 것이 먼저다")
        for typing in ["ㅎ", "호", "회", "횡", "회으", "회의", "회읠", "회의ㄹ", "회의로", "회의록"] { #expect(find(typing).contains("회의록 정리"), "\(typing)") }
        #expect(find("예산 표") == ["표에 예산을 넣어 줘"], "낱말의 차례가 달라도 찾는다")
        #expect(find("총예산") == ["사진 붙이기"] && find("예산").count == 2, "한 낱말의 안에 든 것도 찾는다")
        for typing in ["예산", "예산 ㅍ", "예산 표"] { #expect(find(typing).contains("표에 예산을 넣어 줘"), "\(typing)") }
        #expect(find("의사").isEmpty, "'회의 사진'의 낱말 사이에 걸친 것은 아니다")
        #expect(find("사업 계획") == ["표에 예산을 넣어 줘"], "문서의 이름으로도 찾는다")
        #expect(find("ㄱㄷㄹ").isEmpty && find("ㅁㅊㅂ") == ["맞춤법"], "첫소리로는 이름만 찾는다")
        #expect(find("결론은 다음") == ["회의록 정리"] && find("매출 130억") == ["회의록 정리"], "마크다운의 부호는 없는 것으로 본다")
        #expect(find("없는말").isEmpty)
        #expect(finder.find("총예산", in: all, here: nil).first?.words == "…진을 넣었습니다. 총예산은 그대로입니다")
        #expect(finder.find("회의록", in: all, here: nil).first?.words == nil)
        // 달라진 대화는 새 글로 찾는다.
        var changed = all[3]
        changed.turns.append(.init(ask: "그럼 목차는", answer: "있습니다"))
        #expect(finder.find("목차", in: [changed], here: nil).count == 1 && finder.find("목차", in: all, here: nil).isEmpty)
    }

    @Test("길게 나눈 대화 200개는 뒤에서 읽고, 다 읽으면 다시 찾게 한다. 치는 자리에서는 기다리지 않는다")
    func findsFast() async throws {
        let answer = String(repeating: "이 문단은 여러 줄에 걸쳐 이어지도록 길게 썼다. **예산**과 1234 같은 숫자도 섞어 둔다.\n", count: 25)
        let all = (0..<200).map { index in AssistRecord(file: "/문서/\(index).hwp", changed: .now, turns: (0..<5).map { .init(ask: "요청 \(index) \($0)", answer: answer) }) }
        let finder = RecordFinder()
        let clock = ContinuousClock()
        var isReady = false
        finder.onReady = { isReady = true }
        let first = clock.measure { _ = finder.find("예산", in: all, here: nil) }
        #expect(finder.isPartial)
        for _ in 0..<500 where !isReady { try await Task.sleep(for: .milliseconds(10)) }
        let next = clock.measure { _ = finder.find("없는말이", in: all, here: nil) }
        print("찾기: 처음 \(first), 다음 \(next)")
        #expect(finder.find("예산", in: all, here: nil).count == 200)
    }

    @Test("언제였는지는 가까울수록 자세히 말한다")
    func when() throws {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = try #require(TimeZone(identifier: "Asia/Seoul"))
        let at = { (month: Int, day: Int, hour: Int, year: Int) in calendar.date(from: DateComponents(year: year, month: month, day: day, hour: hour))! }
        let now = at(12, 26, 15, 2026)
        #expect(RecordRow.when(at(12, 26, 9, 2026), now: now, calendar: calendar) == "오늘 오전 9:00")
        #expect(RecordRow.when(at(12, 25, 21, 2026), now: now, calendar: calendar) == "어제 오후 9:00")
        #expect(RecordRow.when(at(3, 2, 9, 2026), now: now, calendar: calendar) == "3월 2일")
        #expect(RecordRow.when(at(3, 2, 9, 2025), now: now, calendar: calendar) == "2025년 3월 2일")
    }
}

/// 엔진이 센 것을 말로 옮기는 규칙
@MainActor
struct ReviewWordsTests {
    private func report(_ figures: [ReviewReport.Figure] = [], keepsLooks: Bool = true) -> ReviewReport { ReviewReport(spots: [], figures: figures, looksKept: keepsLooks) }

    @Test("그대로인 것은 견준 것만, 바뀐 것은 앞에 말한다")
    func facts() {
        #expect(ReviewWords.facts(report(), pages: (3, 3)) == "쪽수, 서식, 원래 있던 숫자는 그대로입니다")
        #expect(ReviewWords.facts(report(keepsLooks: false), pages: (23, 28)) == "23쪽 → 28쪽 · 원래 있던 숫자는 그대로입니다")
        let changed = report([.init(at: "s1/p1", before: "120억", after: "12억"), .init(at: "s1/p2", before: "3명", after: "4명"), .init(at: "s1/p3", before: "2층", after: nil)])
        #expect(ReviewWords.facts(changed, pages: (2, 2)) == "숫자 2곳이 바뀜: 120억 → 12억 등 · 숫자 1개가 없어짐: 2층 · 쪽수, 서식은 그대로입니다")
        #expect(ReviewWords.facts(nil, pages: (2, 3)) == "2쪽 → 3쪽")
    }

    @Test("같은 모양의 변화는 한 줄이고, 바뀌지 않은 예외를 함께 말한다")
    func looks() throws {
        let look = ReviewSpot.Look(char: ["font": ["hangul": "맑은 고딕", "latin": "맑은 고딕"]], para: [:], style: nil, mixed: false, object: [], body: 498, inside: 0, othersBody: 0, othersInside: 349)
        let spot = { (look: ReviewSpot.Look, count: Int) in ReviewSpot(ids: [1], number: 1, kind: .look, at: "s1/p1", page: 1, label: nil, before: nil, after: "", written: [], cut: [], paragraphs: [], count: count, look: look, setting: nil, canRevert: true) }
        #expect(ReviewWords.look(spot(look, 498)) == "글꼴 → 맑은 고딕 · 본문 498문단, 표와 글상자 안 349문단은 그대로")
        let one = ReviewSpot.Look(char: ["bold": true, "size": "14pt"], para: ["alignment": "center", "line_spacing": ["percent": 180]], style: nil, mixed: false, object: [], body: 1, inside: 0, othersBody: 9, othersInside: 0)
        #expect(ReviewWords.look(spot(one, 1)) == "진하게 켬, 글자 크기 → 14pt, 정렬 → 가운데 외 1가지")
        #expect(ReviewWords.spoken(spot(look, 498), acts: nil).hasPrefix("1번, 1쪽, 글꼴 → 맑은 고딕"))
        // 앞의 값을 알면 무엇에서 바뀌었는지도 말한다. 단위는 한 번만 적고, 앞이 여럿이었으면 말하지 않는다.
        var known = ReviewSpot.Look(char: ["size": "14pt", "font": "맑은 고딕"], para: ["line_spacing": ["percent": 180]], style: "개요 1", mixed: false, object: [], body: 1, inside: 0, othersBody: 9, othersInside: 0)
        known.was = .init(char: ["size": "10pt"], para: ["line_spacing": ["percent": 160]], style: "바탕글")
        #expect(ReviewWords.look(spot(known, 1)) == "스타일 바탕글 → 개요 1, 글꼴 → 맑은 고딕, 글자 크기 10 → 14pt 외 1가지")
        var spacing = ReviewSpot.Look(char: [:], para: ["line_spacing": ["percent": 180]], style: nil, mixed: false, object: [], body: 1, inside: 0, othersBody: 9, othersInside: 0)
        spacing.was = .init(char: [:], para: ["line_spacing": ["percent": 160]], style: nil)
        #expect(ReviewWords.look(spot(spacing, 1)) == "줄 간격 160 → 180%")
    }

    @Test("모양의 값은 대화상자와 같은 말로 하고, 엔진이 쓰는 이름은 보이지 않는다")
    func looksInWords() {
        let told = { (char: JSONValue, para: JSONValue) in
            ReviewWords.look(ReviewSpot(ids: [1], number: 1, kind: .look, at: "s1/p1", page: 1, label: nil, before: nil, after: "", written: [], cut: [], paragraphs: [], count: 1, look: ReviewSpot.Look(char: char, para: para, style: nil, mixed: false, object: [], body: 1, inside: 0, othersBody: 0, othersInside: 0), setting: nil, canRevert: true))
        }
        #expect(told([:], ["condense": 20]) == "최소 공백 → 80%")
        #expect(told(["shade": "#FFFF00"], [:]) == "음영 색 → #FFFF00")
        #expect(told(["script": "superscript"], [:]) == "첨자 → 위 첨자")
        #expect(told(["relief": "raised"], [:]) == "양각·음각 → 양각")
        #expect(told(["emphasis": 3], [:]) == "강조점 바뀜")
        #expect(told(["spacing": ["hangul": -5, "latin": -5]], [:]) == "자간 → -5%")
        #expect(told([:], ["무엇": true]) == "기타 모양 켬")
    }

    @Test("글이 없는 문단의 변화도 완결된 말로 한다")
    func emptyChanges() {
        let told = { (kind: ReviewSpot.Kind, count: Int) in ReviewWords.summary(ReviewSpot(ids: [1], number: 1, kind: kind, at: "s1/p1", page: 1, label: nil, before: nil, after: nil, written: [], cut: [], paragraphs: [], count: count, look: nil, setting: nil, canRevert: true)) }
        #expect(told(.added, 1) == "빈 문단 추가" && told(.added, 3) == "빈 문단 3개 추가" && told(.removed, 1) == "빈 문단 삭제" && told(.moved, 1) == "문단 이동")
    }

    @Test("답만 하는 모드에서는 고치는 일을 권하지 않는다")
    func ideas() {
        for focus in [AssistIdea.Focus.none, .text, .table] {
            let own = AssistIdea.ideas(focus, .form, canEdit: false)
            #expect(own.count >= 2 && own.allSatisfy { !$0.edits }, "\(own.map(\.title))")
            #expect(AssistIdea.ideas(focus, .written).count >= 3)
        }
        #expect(AssistIdea.ideas(.none, .form).first?.title == "양식 채우기")
        for stage in [DocumentStage.blank, .template] { #expect(AssistIdea.ideas(.none, stage, canEdit: false).map(\.edits) == [false]) }
    }

    @Test("답의 마크다운은 기호가 아니라 모양으로 보인다")
    func markdown() throws {
        let read = Prose.Block.read
        #expect(read("## **요약**\n\n첫 줄\n- 하나\n  - 둘\n3. 셋\n> 인용\n---\n끝") == [.heading("요약"), .line("첫 줄"), .item(level: 0, mark: "•", "하나"), .item(level: 1, mark: "•", "둘"), .item(level: 0, mark: "3.", "셋"), .quote("인용"), .rule, .line("끝")])
        #expect(read("| 구분 | 금액 |\n|:---|---:|\n| 가\\|나 | 1,200 |\n| 합계 |\n뒤") == [.table([["구분", "금액"], ["가|나", "1,200"], ["합계"]]), .line("뒤")])
        // 오는 중이라 아직 표나 코드가 끝나지 않았어도 읽힌다.
        #expect(read("```swift\nlet a = 1") == [.code("let a = 1")] && read("| 구분 | 금") == [.line("| 구분 | 금")])
        let prose = Prose.make()
        prose.frame = CGRect(x: 0, y: 0, width: 308, height: 10)
        prose.show("## 분기 실적\n표로 **정리**했습니다.\n\n| 분기 | 매출 | 비고 |\n|---|---|---|\n| 1분기 | 1,200 | 접수 창구를 새로 열어 신청이 늘었습니다 |\n| 2분기 | 980 | - |\n\n- 매출은 1분기가 가장 많습니다. 줄이 길어지면 둘째 줄이 글의 처음에 맞습니다.\n  1. 접수\n  2. 처리\n> 숫자의 단위는 만 원입니다.\n---\n`합계`는 문서에 없습니다.")
        let holder = NSView(frame: CGRect(x: 0, y: 0, width: 340, height: 420))
        prose.appearance = NSAppearance(named: .aqua)
        prose.frame = CGRect(x: 16, y: 10, width: 308, height: prose.intrinsicContentSize.height)
        holder.addSubview(prose)
        try Screen.shoot(holder, "assist-markdown")
        #expect(!["#", "**", "|", "---", "`", "> "].contains { prose.string.contains($0) }, "\(prose.string)")
        #expect(prose.intrinsicContentSize.height > 250 && prose.intrinsicContentSize.height < 420, "\(prose.intrinsicContentSize)")
    }

    @Test("물결표와 곱하기는 글자 그대로 보이고, 코드의 원문은 바뀌지 않는다")
    func literalMarks() {
        let prose = Prose.make()
        prose.named = { $0 == "s1/p5" ? "1쪽" : nil }
        for (text, shown) in [
            ("참가자는 10~20명, 예산은 30~40만 원", "참가자는 10~20명, 예산은 30~40만 원"),
            ("9:00~10:00, 13:00~14:00", "9:00~10:00, 13:00~14:00"),
            ("2*3*4 = 24이고 *중요*합니다", "2*3*4 = 24이고 중요합니다"),
            ("~~지운 말~~ 남은 말", "지운 말 남은 말"),
            ("`[s1/p5]`와 `a[s1/p5]~b~`", "1쪽와 a[s1/p5]~b~"),
            ("금요일입니다 [s1/p99].", "금요일입니다."),
            ("첫 문단[s1/p5]을 줄이고 표([s1/p5])를", "첫 문단 1쪽을 줄이고 표(1쪽)를"),
            ("``a`[s1/p5]`` 다음", "a`[s1/p5] 다음"),
            ("\\`10~20, 30~40\\`", "`10~20, 30~40`"),
        ] {
            prose.show(text)
            #expect(prose.string == shown, "\(text)")
        }
        prose.show("| 기간 | 인원 |\n|---|---|\n| 1~2월, 3~4월 | 10~20명, 5~6명 |")
        #expect(prose.string.contains("1~2월, 3~4월") && prose.string.contains("10~20명, 5~6명"))
        #expect(Prose.settled("```\n[s1/p5]\n```\n[s1/p5]") { _ in 3 } == "```\n[s1/p5]\n```\n3쪽")
    }

    @Test("보이던 곳이 없어지면 쪽 번호는 글로 남고 누를 수 없다")
    func lostPlace() {
        let prose = Prose.make()
        var places = ["s1/p5": "1쪽", "s1/p7": "2쪽"]
        prose.named = { places[$0] }
        prose.show("세 항목([s1/p5]~[s1/p7])을 줄였습니다[s1/p99].")
        let links = { () -> Int in
            var count = 0
            prose.textStorage?.enumerateAttribute(.link, in: NSRange(location: 0, length: prose.string.utf16.count)) { link, _, _ in count += link == nil ? 0 : 1 }
            return count
        }
        #expect(prose.string == "세 항목(1쪽~2쪽)을 줄였습니다." && links() == 2)
        places["s1/p7"] = nil
        prose.render()
        #expect(prose.string == "세 항목(1쪽~2쪽)을 줄였습니다." && links() == 1)
    }

    @Test("한도가 풀리는 때는 오늘이면 시각만 말한다")
    func times() throws {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = try #require(TimeZone(identifier: "Asia/Seoul"))
        let now = try #require(calendar.date(from: DateComponents(year: 2026, month: 12, day: 26, hour: 10)))
        #expect(AssistTrouble.time(now.addingTimeInterval(3 * 3600 + 2400), now, calendar: calendar) == "오후 1:40")
        #expect(AssistTrouble.time(now.addingTimeInterval(3 * 86400), now, calendar: calendar).contains("29"))
    }
}
