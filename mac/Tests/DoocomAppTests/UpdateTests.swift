import AppKit
import Sparkle
import Testing

@testable import DesignSystem
@testable import DoocomApp
@testable import DoocomKit

/// 업데이트. Sparkle 대신 무엇을 시켰는지만 적는 엔진을 넣는다. 진짜로 바뀌는지는 `docs/releasing.md`의 가짜 서버로 본다.
@MainActor
@Suite(.serialized)
struct UpdateTests {
    private final class Fake: UpdateEngine {
        var did: [String] = []
        var fails = false
        func start(checksDaily: Bool) throws {
            if fails { throw CocoaError(.featureUnsupported) }
            did.append("start \(checksDaily)")
        }
        func check() { did.append("check") }
        func install() { did.append("install") }
        func dismiss() { did.append("dismiss") }
        func stop() { did.append("stop") }
        func relaunch() { did.append("relaunch") }
        func cancel() { did.append("cancel") }
    }

    private static let news = """
        ## 새로 된 것

        - **두 쪽 나란히** 보기. 보기 메뉴와 상태줄에서 고릅니다.
        - 여러 문서를 한 윈도우의 탭으로 엽니다. 전처럼 따로 열려면 설정 › 일반에서 바꾸세요.
        - 작업 기록에서 아까로 돌아가고, 저장 시점과 비교합니다.

        ## 고친 것

        - 표의 바깥 테두리를 두 번 눌러도 아무 일이 없던 것
        - 긴 문서에서 쪽을 넘길 때 읽던 줄을 놓치던 것
        - 암호를 건 문서를 다른 이름으로 저장할 때 암호를 두 번 묻던 것
        """
    private static let next = Release(version: "0.5.0", news: news)

    /// 닫아도 되는지 묻는 것을 붙들어 두는 문서. 시험이 `answer`로 답한다.
    private final class Paper: NSDocument {
        var edits = 0
        private(set) var asked = 0
        private(set) var isClosed = false
        private var asker: (delegate: NSObject, selector: Selector)?
        override func canClose(withDelegate delegate: Any, shouldClose selector: Selector?, contextInfo: UnsafeMutableRawPointer?) {
            asked += 1
            if let delegate = delegate as? NSObject, let selector { asker = (delegate, selector) }
        }
        func answer(_ does: Bool) {
            guard let own = asker else {
                Issue.record("묻지 않았다")
                return
            }
            asker = nil
            typealias Answer = @convention(c) (NSObject, Selector, NSDocument, Bool, UnsafeMutableRawPointer?) -> Void
            unsafeBitCast(own.delegate.method(for: own.selector), to: Answer.self)(own.delegate, own.selector, self, does, nil)
        }
        override func close() { isClosed = true }
    }

    private func leaving(_ papers: [Paper], store: UserDefaults? = nil) -> Leaving {
        let own = Leaving(store: store)
        own.documents = { papers.filter { !$0.isClosed } }
        own.asker.mark = { "\(($0 as? Paper)?.edits ?? 0)" }
        return own
    }

    private func make(_ store: UserDefaults? = nil, _ papers: [Paper] = []) -> (Updates, Fake) {
        let leaving = leaving(papers)
        let (own, engine) = (Updates(store: store, version: "0.4.1", leaving: leaving), Fake())
        own.use(engine, checksDaily: true)
        return (own, engine)
    }

    @Test("자동 확인이 찾으면 창 없이 단추만 두고, 누르면 새로 확인한다. 더 새 판이 나오면 그것을 말한다")
    func quiet() {
        let (own, engine) = make()
        #expect(own.badge == nil)
        own.note(Self.next)
        #expect(own.badge == "0.5.0으로 업데이트" && own.phase == .none)
        own.note(Release(version: "0.5.1", news: ""))
        #expect(own.badge == "0.5.1로 업데이트")
        own.open()
        #expect(engine.did == ["start true", "check"] && own.phase == .checking)
        // 내린 판은 더 알리지 않는다.
        own.note(nil)
        #expect(own.badge == nil)
    }

    @Test("알린 새 판은 다시 켜도 남고, 그 판이 되면 사라진다")
    func offerKept() throws {
        let name = "doocom-update-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        make(store).0.note(Self.next)
        #expect(Updates(store: store, version: "0.4.1").badge == "0.5.0으로 업데이트")
        #expect(Updates(store: store, version: "0.4.10").badge == "0.5.0으로 업데이트", "버전은 글자가 아니라 수로 견준다")
        #expect(Updates(store: store, version: "0.5.0").badge == nil)
        #expect(Updates(store: store, version: "0.4.1").badge == nil, "지운 것이 되살아나지 않는다")
        // 시험판을 쓰는 사람에게 같은 번호의 정식판이 나왔다.
        make(store).0.note(Release(version: "0.5.0", news: "", build: "0.5.0"))
        #expect(Updates(store: store, version: "0.5.0-rc1", build: "0.5.0fc1").badge == "0.5.0으로 업데이트")
        #expect(Updates(store: store, version: "0.5.0", build: "0.5.0").badge == nil)
    }

    @Test("받고, 취소하고, 준비되고, 거두고, 다시 켜기까지 시킨 일이 한 번씩만 간다")
    func steps() {
        let paper = Paper()
        let (own, engine) = make(nil, [paper])
        own.check()
        own.phase = .found(Self.next)
        own.install()
        own.phase = .downloading(Self.next, 0.3)
        #expect(own.badge == "0.5.0 받는 중")
        own.install()
        own.stop()
        #expect(own.phase == .none && own.badge == "0.5.0으로 업데이트", "취소해도 새 판이 있다는 것은 남는다")
        #expect(engine.did == ["start true", "check", "install", "stop"])
        engine.did = []
        own.phase = .ready(Self.next, canCancel: true)
        own.stop()
        own.cancel()
        own.cancel()
        #expect(engine.did == ["cancel"] && own.phase == .none)
        engine.did = []
        own.phase = .ready(Self.next, canCancel: true)
        // 저장 묻기에서 취소하면 업데이트에는 아무 말도 가지 않는다. 아직 거둘 수도 있다.
        own.relaunch()
        own.relaunch()
        #expect(engine.did.isEmpty && own.phase == .ready(Self.next, canCancel: true))
        #expect(paper.asked == 1, "묻는 중에 또 묻지 않는다")
        paper.answer(false)
        #expect(engine.did.isEmpty && own.phase == .ready(Self.next, canCancel: true) && !paper.isClosed)
        // 묻는 동안 업데이트를 취소하면, 저장에 답해도 문서는 닫히지 않는다.
        own.relaunch()
        own.cancel()
        paper.answer(true)
        #expect(engine.did == ["cancel"] && own.phase == .none && !paper.isClosed && !own.leaving.willRelaunch)
        // 시트를 둔 채 취소하고 다시 받아도, 옛 시트의 답이 앱을 끝내지 않는다.
        own.phase = .ready(Self.next, canCancel: true)
        own.relaunch()
        own.cancel()
        own.phase = .ready(Self.next, canCancel: true)
        paper.answer(true)
        #expect(!paper.isClosed && own.phase == .ready(Self.next, canCancel: true))
        engine.did = []
        own.phase = .ready(Self.next, canCancel: true)
        own.relaunch()
        paper.answer(true)
        #expect(engine.did == ["relaunch"] && own.phase == .quitting(Self.next) && paper.isClosed)
        // 다 닫았는데도 끝나지 않으면 다시 누를 수 있다. 이미 알렸으므로 거둘 수는 없다.
        own.stayed()
        #expect(own.phase == .ready(Self.next, canCancel: false) && own.badge == "0.5.0으로 다시 켜기")
        own.cancel()
        own.relaunch()
        #expect(engine.did == ["relaunch", "relaunch"] && own.phase == .quitting(Self.next))
    }

    @Test("누르자마자 창을 닫아도 받는 것이 이어지고, 창을 닫은 사이 실패한 까닭은 다시 열 때 보인다")
    func quickHands() {
        let (own, engine) = make()
        own.phase = .found(Self.next)
        own.install()
        #expect(own.phase == .downloading(Self.next, nil), "엔진이 답하기 전에도 받는 중이다")
        own.later()
        #expect(engine.did == ["start true", "install"] && own.badge == "0.5.0 받는 중")
        let trouble = UpdateTrouble("까닭")
        own.phase = .failed(trouble)
        own.open()
        #expect(own.phase == .failed(trouble) && !engine.did.contains("check"))
        own.later()
        own.open()
        #expect(engine.did.last == "check")
    }

    @Test("창을 닫으면 받던 것은 이어 받고, 묻던 것은 다음에 묻는다")
    func closing() {
        let (own, engine) = make()
        own.phase = .downloading(Self.next, 0.5)
        own.later()
        #expect(own.phase == .downloading(Self.next, 0.5) && engine.did == ["start true"])
        own.phase = .ready(Self.next, canCancel: true)
        own.later()
        #expect(own.phase == .ready(Self.next, canCancel: true))
        own.phase = .found(Self.next)
        own.later()
        #expect(own.phase == .none && own.badge != nil && engine.did.last == "dismiss")
        for phase: UpdatePhase in [.latest, .failed(UpdateTrouble("까닭"))] {
            own.phase = phase
            own.later()
            #expect(own.phase == .none)
        }
    }

    @Test("앱을 바꿀 수 없는 자리면 확인하지 않고 옮기라고 한다. 시작하지 못하면 없는 기능으로 둔다")
    func places() {
        let old = Updates.canReplace
        defer { Updates.canReplace = old }
        Updates.canReplace = { false }
        let (own, engine) = make()
        own.open()
        #expect(own.phase == .failed(.place) && engine.did == ["start true"])
        let (broken, fake) = (Updates(store: nil, version: "0.4.1"), Fake())
        fake.fails = true
        broken.use(fake, checksDaily: true)
        #expect(!broken.isAvailable)
        // 묶음 없이 돌면 엔진을 만들지 않는다.
        #expect(SparkleEngine.make(own) == nil)
    }

    @Test("업데이트할 수 없는 앱이면 메뉴가 흐리고 까닭을 말한다")
    func menu() throws {
        let old = Updates.shared
        defer { Updates.shared = old }
        Updates.shared = Updates(store: nil)
        let bench = Bench(try Report.make())
        #expect(CommandTable["app.update"].unavailable(in: bench.window.stateNow)?.contains("업데이트할 수 없습니다") == true)
        Updates.shared = make().0
        #expect(CommandTable["app.update"].unavailable(in: bench.window.stateNow) == nil)
    }

    @Test("모두 닫아도 된다고 해야 닫는다. 하나라도 취소하면 아무것도 닫지 않고, 묻는 사이에 고친 문서는 다시 묻는다")
    func asking() {
        let papers = [Paper(), Paper(), Paper()]
        let own = leaving(papers)
        var answers: [Bool] = []
        own.asker.ask { answers.append($0) }
        papers[0].answer(true)
        #expect(papers.map(\.asked) == [1, 1, 0], "하나씩 묻는다")
        papers[1].answer(false)
        #expect(answers == [false] && papers.allSatisfy { !$0.isClosed } && papers[2].asked == 0)
        own.asker.ask { answers.append($0) }
        papers[0].answer(true)
        papers[0].edits += 1
        papers[1].answer(true)
        #expect(papers.map(\.asked) == [3, 2, 0])
        papers[0].answer(true)
        papers[2].answer(true)
        #expect(answers == [false, true] && papers.allSatisfy { !$0.isClosed }, "닫는 것은 따로 시킨다")
        // 거두면 듣던 답까지만 듣고 다음 문서에는 묻지 않는다.
        let asked = papers.map(\.asked)
        own.asker.ask { answers.append($0) }
        own.asker.callOff()
        papers[0].answer(true)
        #expect(answers == [false, true, false] && papers.map(\.asked) == [asked[0] + 1, asked[1], asked[2]])
        own.close()
        #expect(papers.map(\.isClosed) == [true, true, true])
    }

    @Test("대화상자가 열린 문서가 있으면 묻지 않고 그 창을 앞으로 가져온다")
    func covered() throws {
        let url = try temporaryFolder().appending(path: "가.hwpx")
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
        let document = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
        document.recovery = nil
        document.makeWindowControllers()
        defer { document.close() }
        let bench = Bench(showing: try #require(document.windowControllers.first as? DocumentWindowController))
        #expect(!document.holdsLeaving(isAsked: false))
        bench.window.present(.createTable)
        #expect(bench.window.isCovered && document.holdsLeaving(isAsked: false) && document.holdsLeaving(isAsked: true))
        let mark = document.mark
        #expect(mark == document.mark)
        bench.window.dialog?.close()
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p3", "text": "가"])])
        #expect(mark != document.mark)
    }

    @Test("다시 켜려고 닫은 문서와 그 뒤에 연 문서를 끝날 때의 경로로 한 번 적고, 실패하거나 끝나지 않으면 닫은 것을 돌려놓는다")
    func reopening() throws {
        let name = "doocom-leaving-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        let open = Leaving.open
        defer { store.removePersistentDomain(forName: name); Leaving.open = open }
        var opened: [[String]] = []
        Leaving.open = { files, then in
            if !files.isEmpty { opened.append(files.flatMap(\.files).map(\.lastPathComponent)) }
            then()
        }
        let folder = try temporaryFolder()
        func paper(_ name: String) throws -> Paper {
            let own = Paper()
            own.fileURL = folder.appending(path: name)
            try Data().write(to: folder.appending(path: name))
            return own
        }
        func kept() -> Bool { store.object(forKey: "reopenAfterUpdate") != nil }
        // 그냥 끄다 바뀐 것이면 다시 열지 않는다.
        var papers = [try paper("가.hwpx"), try paper("나.hwpx"), try paper("다.hwpx"), Paper()]
        var own = Leaving(store: store)
        own.documents = { papers.filter { !$0.isClosed } }
        own.write()
        #expect(!kept())
        // 닫은 뒤에 하나를 새로 열었다. 저장하며 이름이 바뀐 것과 그사이 지운 것이 있다.
        own.close()
        papers[0].fileURL = folder.appending(path: "새 이름.hwpx")
        try Data().write(to: folder.appending(path: "새 이름.hwpx"))
        try FileManager.default.removeItem(at: folder.appending(path: "다.hwpx"))
        papers.append(try paper("뒤에 연 것.hwpx"))
        own.write()
        Leaving(store: store).reopen()
        Leaving(store: store).reopen()
        #expect(opened == [["새 이름.hwpx", "나.hwpx", "뒤에 연 것.hwpx"]], "읽으면 지운다")
        // 다 닫은 뒤에 앱이 끝나지 않았다. 돌려놓고, 다시 누르면 다시 묻는다. 그대로 끄면 다시 켜지므로 적는다.
        for fails in [false, true] {
            opened = []
            papers = [try paper("나.hwpx")]
            own = Leaving(store: store)
            own.documents = { papers.filter { !$0.isClosed } }
            var backs = 0
            own.onBack = { backs += 1 }
            let (updates, engine) = (Updates(store: nil, version: "0.4.1", leaving: own), Fake())
            updates.use(engine, checksDaily: true)
            updates.phase = .ready(Self.next, canCancel: true)
            updates.relaunch()
            papers[0].answer(true)
            #expect(updates.phase == .quitting(Self.next) && opened.isEmpty)
            if !fails {
                updates.stayed()
                #expect(opened == [["나.hwpx"]] && backs == 1)
                papers = [try paper("나.hwpx"), try paper("라.hwpx")]
                own.write()
                #expect(store.stringArray(forKey: "reopenAfterUpdate")?.map { ($0 as NSString).lastPathComponent } == ["나.hwpx", "라.hwpx"])
                store.removeObject(forKey: "reopenAfterUpdate")
                updates.relaunch()
                #expect(papers[0].asked == 1 && engine.did.filter { $0 == "relaunch" }.count == 1)
                papers[0].answer(true)
                papers[1].answer(true)
                #expect(engine.did.filter { $0 == "relaunch" }.count == 2)
                opened = []
            }
            updates.phase = .failed(UpdateTrouble("까닭"))
            #expect(opened == [fails ? ["나.hwpx"] : ["나.hwpx", "라.hwpx"]])
            own.write()
            #expect(!kept())
        }
    }

    /// 창의 모습마다: 이름, 단추들. 마지막 단추에 초점이 있고 Return으로 눌린다.
    private static let states: [(String, UpdatePhase, [String])] = [
        ("확인 중", .checking, ["취소"]),
        ("최신", .latest, ["닫기"]),
        ("새 판", .found(next), ["나중에", "업데이트"]),
        ("새 판-바뀐 점 없음", .found(Release(version: "0.5.0", news: "")), ["나중에", "업데이트"]),
        ("받는 중", .downloading(next, 0.42), ["취소"]),
        ("푸는 중", .unpacking(next), []),
        ("준비됨", .ready(next, canCancel: true), ["업데이트 취소", "나중에", "지금 다시 켜기"]),
        ("준비됨-취소한 뒤", .ready(next, canCancel: false), ["나중에", "지금 다시 켜기"]),
        ("다시 켜는 중", .quitting(next), []),
        ("실패", .failed(UpdateTrouble("서버에 연결하지 못했습니다. 잠시 뒤에 다시 시도하세요.")), ["닫기", "직접 내려받기", "다시 시도"]),
        ("실패-옮기기", .failed(.place), ["닫기"]),
    ]

    @Test("상태마다의 창. 넘치거나 겹치지 않고, 지금 할 일의 단추에 초점이 있다")
    func window() throws {
        defer { Look.wear(Look.usual) }
        for (style, choice) in [("솔리드", Look.Choice(.solid)), ("리퀴드", Look.Choice(.liquid, cover: 0.6))] {
            Look.wear(choice)
            for (looks, appearance) in Screen.appearances {
                let (own, _) = make()
                let view = UpdateView(own) {}
                let window = NSWindow(contentRect: view.frame, styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: true)
                (window.titlebarAppearsTransparent, window.backgroundColor, window.appearance) = (true, Palette.panel, NSAppearance(named: appearance))
                window.contentView = view
                window.makeFirstResponder(view.start)
                for (name, phase, buttons) in Self.states {
                    own.phase = phase
                    RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
                    #expect(Screen.faults(in: view).isEmpty, "\(name): \(Screen.faults(in: view))")
                    let shown = view.descendants(PushButton.self).filter { !$0.isHiddenOrHasHiddenAncestor }
                    #expect(shown.map(\.title) == buttons, "\(name)")
                    if let last = shown.last { #expect(window.firstResponder === last, "\(name): 글쇠로 이어 갈 수 있어야 한다") }
                    try Screen.shoot(view, "업데이트-\(name)-\(style)-\(looks)")
                }
            }
        }
    }

    @Test("받는 비율이 바뀌어도 단추를 새로 만들지 않고, 막대와 읽는 말이 따라간다")
    func progress() throws {
        let (own, _) = make()
        own.phase = .downloading(Self.next, nil)
        let view = UpdateView(own) {}
        let bar = try #require(view.descendants(NSProgressIndicator.self).first)
        #expect(bar.isIndeterminate)
        let button = view.descendants(PushButton.self).first
        own.phase = .downloading(Self.next, 0.25)
        #expect(!bar.isIndeterminate && bar.doubleValue == 0.25 && bar.accessibilityValueDescription() == "25%")
        #expect(view.descendants(PushButton.self).first === button)
    }

    @Test("첫 화면의 버전 아래와 상태줄에 조용한 단추가 생기고 사라진다")
    func badges() throws {
        let old = Updates.shared
        defer { Updates.shared = old }
        let (own, engine) = make()
        Updates.shared = own
        let start = StartView(recents: [])
        let bench = Bench(try Report.make())
        bench.resize(CGSize(width: 1240, height: 800))
        func shown(_ view: NSView) -> [String] { view.descendants(ToolButton.self).filter { !$0.isHiddenOrHasHiddenAncestor && $0.title.hasPrefix("0.5.0") }.map(\.title) }
        #expect(shown(start).isEmpty && shown(bench.window.workspace.status).isEmpty)
        var said: [String] = []
        let (listening, post) = (Announcer.isListening, Announcer.post)
        defer { (Announcer.isListening, Announcer.post) = (listening, post) }
        (Announcer.isListening, Announcer.post) = ({ true }, { text, _ in said.append(text) })
        own.note(Self.next)
        #expect(shown(start) == ["0.5.0으로 업데이트"] && shown(bench.window.workspace.status) == ["0.5.0으로 업데이트"])
        #expect(said.isEmpty, "하던 일에 끼어들지 않는다")
        bench.window.workspace.layoutSubtreeIfNeeded()
        #expect(Screen.faults(in: bench.window.workspace.status).isEmpty, "\(Screen.faults(in: bench.window.workspace.status))")
        try Screen.shoot(bench.window.workspace, "업데이트-상태줄")
        try Screen.shoot(start, "업데이트-첫 화면")
        var opened = 0
        start.onUpdate = { opened += 1 }
        try #require(start.descendants(ToolButton.self).first { $0.title == "0.5.0으로 업데이트" }).press()
        #expect(opened == 1 && engine.did == ["start true"])
        own.note(nil)
        #expect(shown(start).isEmpty && shown(bench.window.workspace.status).isEmpty)
    }

    @Test("창을 닫은 뒤에 늦게 온 확인은 되살아나지 않고, 답을 쥐고 있지도 않는다")
    func lateAnswers() {
        let (own, _) = make()
        let engine = SparkleEngine(own)
        // 확인을 누르고 Sparkle이 시작하기 전에 닫았다.
        var cancelled = 0
        engine.showUserInitiatedUpdateCheck { cancelled += 1 }
        #expect(cancelled == 1 && own.phase == .none)
        // 결과가 먼저 와도 놓는다. 쥐고 있으면 다음 날의 확인이 막힌다.
        var acknowledged = 0
        engine.showUpdateNotFoundWithError(CocoaError(.featureUnsupported)) { acknowledged += 1 }
        engine.showUpdaterError(CocoaError(.featureUnsupported)) { acknowledged += 1 }
        #expect(acknowledged == 2 && own.phase == .none)
        // 기다리던 확인이면 받는다.
        own.phase = .checking
        engine.showUserInitiatedUpdateCheck { cancelled += 1 }
        engine.stop()
        engine.stop()
        #expect(cancelled == 2, "취소는 한 번만 간다")
        // 받기가 시작되기 전에 취소했으면, 시작하자마자 멈춘다.
        own.phase = .none
        engine.showDownloadInitiated { cancelled += 1 }
        #expect(cancelled == 3 && own.phase == .none)
        // 그래도 다 받았으면 거둔다. 닫기로 답하면 앱을 끌 때 바뀐다.
        var answers: [Int] = []
        engine.showReady { answers.append($0.rawValue) }
        #expect(answers == [SPUUserUpdateChoice.skip.rawValue] && own.phase == .none)
        // 답은 한 번만 간다.
        answers = []
        own.phase = .downloading(Self.next, 1)
        engine.showReady { answers.append($0.rawValue) }
        #expect(own.phase == .ready(Self.next, canCancel: true))
        engine.cancel()
        engine.cancel()
        #expect(answers.count == 1)
    }

    @Test("Sparkle의 오류를 사람이 아는 말과 할 수 있는 일로 바꾼다")
    func troubles() {
        func sparkle(_ code: Int, _ under: NSError? = nil) -> NSError { NSError(domain: "SUSparkleErrorDomain", code: code, userInfo: under.map { [NSUnderlyingErrorKey: $0] } ?? [:]) }
        let offline = NSError(domain: NSURLErrorDomain, code: NSURLErrorNotConnectedToInternet)
        #expect(SparkleEngine.trouble(sparkle(2001, offline)).text.hasPrefix("인터넷에 연결되어 있지 않습니다"))
        #expect(SparkleEngine.trouble(sparkle(2001, NSError(domain: NSURLErrorDomain, code: NSURLErrorTimedOut))).text.hasPrefix("서버에 연결하지 못했습니다"))
        #expect(SparkleEngine.trouble(sparkle(2001, NSError(domain: NSURLErrorDomain, code: NSURLErrorNetworkConnectionLost))).text.contains("연결이 끊겼습니다"))
        // 실제로 바꾼 dmg를 받았을 때 온 것: 4005에 까닭이 들어 있다.
        #expect(SparkleEngine.trouble(sparkle(4005, sparkle(3001))).text.contains("원래의 것과 달라"))
        #expect(SparkleEngine.trouble(sparkle(1000)).text.contains("믿을 수 없어"))
        #expect(SparkleEngine.trouble(sparkle(1003)) == .place && SparkleEngine.trouble(sparkle(1005)) == .place)
        #expect(SparkleEngine.trouble(sparkle(4012)).ways == [.download])
        #expect(!SparkleEngine.trouble(sparkle(9999)).text.contains("9999"))
        // 새 판이 있어도 이 Mac에서 못 쓰면 '최신'이라고 하지 않는다.
        func none(_ reason: Int32) -> UpdateTrouble? { SparkleEngine.unfit(NSError(domain: "SUSparkleErrorDomain", code: 1001, userInfo: ["SUNoUpdateFoundReason": NSNumber(value: reason)])) }
        #expect(none(1) == nil && none(2) == nil && none(3)?.text.contains("macOS를 업데이트") == true && none(5)?.ways == [])
    }
}
