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
    private struct Stage {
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

        func finish() { wait("답이 끝나지 않는다") { !assistant.isWorking } }
        func send(_ text: String) {
            panel.composer.text = text
            panel.composer.onSend(text)
        }
        func touch(_ name: String) { FileManager.default.createFile(atPath: folder.appending(path: name).path, contents: nil) }
        func has(_ name: String) -> Bool { FileManager.default.fileExists(atPath: folder.appending(path: name).path) }
        func read(_ name: String) -> String { (try? String(contentsOf: folder.appending(path: name), encoding: .utf8)) ?? "" }
    }

    /// 가짜 AI를 이 Mac의 AI인 것처럼 두고 두컴 AI를 연 창
    private func open(_ script: String, _ session: EngineSession? = nil, size: CGSize = CGSize(width: 1300, height: 860), statuses: [AssistAgent.Status] = [.signedIn, .signedOut], isReady: Bool = true) throws -> Stage {
        let folder = try temporaryFolder()
        try script.write(to: folder.appending(path: "script"), atomically: true, encoding: .utf8)
        let fake = folder.appending(path: "claude")
        try FileManager.default.copyItem(at: URL(filePath: #filePath).appending(path: "../../../../apps/cli/tests/fake_ai.py").standardized, to: fake)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: fake.path)
        let center = AssistCenter(folder: folder.appending(path: "ai"))
        center.pretend(AssistAgents(path: "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin", agents: zip(["claude", "codex"], statuses).map { AssistAgent(kind: $0, program: fake.path, status: $1, plan: $0 == "claude" ? "max" : nil, login: "\($0) login") }))
        AssistCenter.shared = center
        let bench = Bench(try session ?? Report.make())
        bench.window.preferences.assistIsReady = isReady
        bench.window.preferences.assistIsOn = true
        bench.resize(size)
        bench.window.perform("view.assist")
        bench.window.workspace.layoutSubtreeIfNeeded()
        return Stage(bench: bench, folder: folder)
    }

    private static let edits = #"""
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
        #expect(own.remedy == .checkLogin(command: "claude login") && own.told.contains("로그인이 풀렸습니다"))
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

    @Test("암호가 걸린 문서는 보내기 전에 한 번 묻고, 보내지 않으면 적은 글이 남는다")
    func asks() throws {
        let stage = try open("say 네\n---\nsay 네")
        try stage.bench.session.setPassword(["k", "7", "x"].joined())
        stage.send("요약해 줘")
        #expect(!stage.assistant.isWorking && stage.assistant.turns.isEmpty && stage.assistant.asking == "요약해 줘")
        #expect(stage.window.window?.firstResponder is PillButton && (stage.window.window?.firstResponder as? PillButton)?.title == "보내지 않기")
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

    @Test("켜지 않으면 단추도 판도 없고, 처음 켜면 어느 AI인지 먼저 고른다")
    func starts() throws {
        let plain = Bench(try Report.make())
        #expect(plain.window.workspace.assist == nil && plain.window.assistant == nil)
        #expect(plain.window.window?.toolbar?.items.contains { $0.itemIdentifier.rawValue == "view.assist" } == false)
        let stage = try open("say 네", isReady: false)
        #expect(stage.panel.composer.isHidden)
        try Screen.shoot(stage.window.workspace, "assist-setup")
        let use = try #require(stage.panel.descendants(PillButton.self).first { $0.title == "쓰기" })
        use.press()
        #expect(!stage.panel.composer.isHidden && stage.window.preferences.assistAgent == "claude")
        // 끄면 모두 사라진다.
        stage.window.preferences.assistIsOn = false
        NotificationCenter.default.post(name: Preferences.changed, object: stage.window.preferences)
        #expect(stage.window.workspace.assist == nil && stage.window.assistant == nil && !stage.window.state.panels.assist)
    }

    @Test("좁은 창에서는 사이드바를 접고, 더 좁으면 본문 위에 겹친다")
    func floats() {
        var view = ViewOptions(sidebar: true)
        view.assist = true
        let wide = PanelRule.visible(view, width: 1300)
        #expect(wide == Panels(sidebar: true, inspector: false, assist: true, floats: false))
        #expect(PanelRule.visible(view, width: 1000) == Panels(sidebar: false, inspector: false, assist: true, floats: false))
        #expect(PanelRule.visible(view, width: 760) == Panels(sidebar: false, inspector: false, assist: true, floats: true))
    }

    @Test("어두운 화면과 리퀴드, 좁은 창에서도 잘리거나 겹치지 않는다")
    func fits() throws {
        for (name, appearance, size) in [("light", NSAppearance.Name.aqua, CGSize(width: 1240, height: 900)), ("dark", .darkAqua, CGSize(width: 1240, height: 900)), ("narrow", .aqua, CGSize(width: 700, height: 600))] {
            let stage = try open(Self.edits, size: size)
            stage.window.window?.appearance = NSAppearance(named: appearance)
            #expect(Screen.faults(in: stage.panel).isEmpty, "\(name) 빈 화면: \(Screen.faults(in: stage.panel))")
            try Screen.shoot(stage.window.workspace, "assist-empty-\(name)")
            stage.send("표의 빈칸을 채우고 본문을 다듬어 줘. 숫자는 그대로 둬")
            stage.finish()
            stage.panel.open(stage.assistant.report?.spots.first)
            stage.bench.settle()
            let faults = Screen.faults(in: stage.panel).filter { !$0.contains("Prose") }
            #expect(faults.isEmpty, "\(name): \(faults)")
            try Screen.shoot(stage.window.workspace, "assist-open-\(name)")
        }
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
        #expect(ReviewWords.spoken(spot(look, 498)).hasPrefix("1번, 1쪽, 글꼴 → 맑은 고딕"))
    }

    @Test("고친 글은 바뀐 말과 그 앞뒤만 보인다")
    func excerpts() throws {
        let spot = { (before: String, after: String) in ReviewSpot(ids: [1], number: 1, kind: .text, at: "s1/p1", page: 1, label: nil, before: before, after: after, written: [], cut: [], paragraphs: [], count: 1, look: nil, setting: nil, canRevert: true) }
        let own = try #require(ReviewWords.changed(spot("올해 예산은 모두 합해 120억 원이며 내년에는 더 늘릴 계획이다.", "올해 예산은 모두 합해 12억 원이며 내년에는 더 늘릴 계획이다.")))
        #expect(own.old == .init(head: "올해 예산은 모두 합해 ", body: "120억", tail: " 원이며 내년에는 더…"))
        #expect(own.new.body == "12억")
        #expect(ReviewWords.line(spot("하나 둘 셋", "하나 셋")).value == "지움: 둘")
        #expect(ReviewWords.line(spot("앞의 말", "완전히 새 글")).value == "완전히 새 글")
        #expect(ReviewWords.changed(spot("", "새 글")) == nil)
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
