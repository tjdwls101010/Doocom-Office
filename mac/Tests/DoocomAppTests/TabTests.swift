import AppKit
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 문서 윈도우를 탭으로 묶고, 떼고, 합치고, 닫는다. 화면에 없는 윈도우끼리도 macOS의 탭 묶음이 된다.
@MainActor
@Suite(.serialized)
final class TabTests {
    private var documents: [HancomDocument] = []
    /// 맨 앞이라고 볼 윈도우
    private var front: NSWindow?
    /// 문서가 아닌 구성원
    private var others: [Guest] = []
    private let old = (Tabs.windows, Tabs.others, Tabs.candidates, Tabs.standing, Tabs.travel, Tabs.patience, DocumentController.onShow, NSWindow.allowsAutomaticWindowTabbing)

    init() {
        _ = NSApplication.shared
        NSWindow.allowsAutomaticWindowTabbing = false
        Tabs.windows = { [unowned self] in MainActor.assumeIsolated { self.documents.compactMap { $0.windowControllers.first?.window } } }
        Tabs.others = { [unowned self] in MainActor.assumeIsolated { self.others.compactMap(\.window) } }
        Tabs.candidates = { [unowned self] in MainActor.assumeIsolated { [self.front].compactMap { $0 } } }
        Tabs.standing = { _ in Tabs.Standing() }
    }

    /// 시험마다 끝에 부른다. `deinit`은 다음 시험이 시작한 뒤에 돌 수 있다.
    private func end() {
        for own in documents { own.close() }
        for own in others { own.close() }
        (Tabs.windows, Tabs.others, Tabs.candidates, Tabs.standing, Tabs.travel, Tabs.patience, DocumentController.onShow, NSWindow.allowsAutomaticWindowTabbing) = old
    }

    /// 파일에 있는 문서를 열어 창까지 만든다. 자리는 정하지 않는다.
    private func open(_ name: String = "보고서.hwpx") throws -> HancomDocument {
        let url = try temporaryFolder().appending(path: name)
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
        let own = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
        own.recovery = nil
        own.makeWindowControllers()
        documents.append(own)
        return own
    }

    /// 사람이 연 것처럼 자리를 정한다.
    private func show(_ own: HancomDocument) {
        Tabs.place(window(own)) { [self] _ in
            Tabs.select(window(own))
            front = window(own)
        }
    }

    private func controller(_ own: NSDocument) -> DocumentWindowController { own.windowControllers.first as! DocumentWindowController }
    private func window(_ own: NSDocument) -> DocumentWindow { controller(own).window as! DocumentWindow }
    private func type(_ text: String, _ own: NSDocument) { controller(own).pageView.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0)) }
    private func text(_ own: NSDocument) -> String { controller(own).session.paragraphs.map(\.text).joined(separator: "\n") }
    private func wait(until isDone: () -> Bool) { for _ in 0..<300 where !isDone() { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) } }
    private func names(_ own: NSDocument) -> [String] { Tabs.all(with: window(own)).map { ($0.windowController?.document as? NSDocument)?.fileURL?.deletingPathExtension().lastPathComponent ?? "" } }
    private func shown(_ own: NSDocument) -> String? { Tabs.all(with: window(own)).first(where: Tabs.isShown).flatMap { ($0.windowController?.document as? NSDocument)?.fileURL?.deletingPathExtension().lastPathComponent } }

    @Test("연 문서는 맨 앞 윈도우의 지금 탭 바로 뒤에 차례대로 놓인다. 혼자 떠 있던 것은 끌려가지 않는다")
    func placing() throws {
        defer { end() }
        let first = try open("가.hwpx")
        show(first)
        #expect(names(first) == ["가"])
        let last = try open("끝.hwpx")
        show(last)
        Tabs.select(window(first))
        for name in ["나.hwpx", "다.hwpx"] { show(try open(name)) }
        #expect(names(first) == ["가", "나", "다", "끝"] && shown(first) == "다")
        // 따로 띄운 것은 그대로다.
        let alone = try open("따로.hwpx")
        #expect(Tabs.detach(window(first)) && names(first) == ["가"] && names(last) == ["나", "다", "끝"] && names(alone) == ["따로"])
        #expect(shown(last) == "다" && window(first).frame.size == window(last).frame.size)
        Tabs.merge(into: window(last))
        #expect(names(last) == ["나", "다", "끝", "가", "따로"] && shown(last) == "다")
        // 다른 묶음에서 사람이 바꾼 차례는 합쳐도 그대로다.
        let more = try ["라", "마"].map { try open("\($0).hwpx") }
        front = nil
        more.forEach(show)
        Tabs.insert(window(more[1]), at: 0, with: window(more[0]))
        Tabs.merge(into: window(last))
        #expect(names(last).suffix(2) == ["마", "라"])
    }

    @Test("새 탭을 받는 것은 쓰던 윈도우다. 다른 데스크탑에 있어도 받고, Dock에 줄여 둔 것은 받지 않는다")
    func receiving() throws {
        defer { end() }
        let (used, beside) = (window(try open("쓰던 것.hwpx")), window(try open("옆의 것.hwpx")))
        let panel = NSWindow()
        typealias Standing = Tabs.Standing
        var all: [(NSWindow, Standing)] = []
        Tabs.candidates = { all.map(\.0) }
        Tabs.standing = { own in all.first { $0.0 === own }!.1 }
        let (away, docked) = (Standing(isHere: false), Standing(isVisible: false, isMiniaturized: true))
        all = [(panel, Standing(isMember: false)), (used, away), (beside, Standing())]
        #expect(Tabs.receiver === used)
        // 되살린 뒤에 앞으로 꺼낼 것은 지금 데스크탑에서만 고른다. 켜기만 해도 화면이 옮겨 가면 안 된다.
        #expect(Tabs.front === beside)
        all = [(used, docked), (beside, away)]
        #expect(Tabs.receiver === beside && Tabs.front == nil)
        all = [(panel, Standing(isMember: false)), (used, docked)]
        #expect(Tabs.receiver == nil)
        // 앱이 뒤에 있으면 주 윈도우가 없다. 마지막에 쓴 문서를 먼저 본다.
        NotificationCenter.default.post(name: NSWindow.didBecomeKeyNotification, object: used)
        #expect(old.2().first { $0 is DocumentWindow } === used)
        NotificationCenter.default.post(name: NSWindow.didBecomeKeyNotification, object: beside)
        #expect(old.2().first { $0 is DocumentWindow } === beside)
    }

    /// 다른 데스크탑에 있는 윈도우 하나와, 화면을 옮겨 달라고 한 것들
    private final class Desktops {
        var isAway = true
        var trips: [NSWindow] = []
        var shown: [String] = []
        /// 사람의 화면이 그 데스크탑에 닿았다.
        func arrive() { isAway = false; tell() }
        func tell() { NSWorkspace.shared.notificationCenter.post(name: NSWorkspace.activeSpaceDidChangeNotification, object: nil) }
    }

    private func away(patience: TimeInterval = 60) throws -> (HancomDocument, Desktops) {
        let first = try open("가.hwpx")
        show(first)
        let own = Desktops()
        Tabs.standing = { _ in Tabs.Standing(isHere: !own.isAway) }
        Tabs.travel = { own.trips.append($0) }
        Tabs.patience = patience
        return (first, own)
    }

    private func arrive(_ document: HancomDocument, _ own: Desktops) {
        Tabs.place(window(document)) { [self] now in
            Tabs.select(now)
            front = now
            own.shown.append((now.windowController?.document as? NSDocument)?.fileURL?.deletingPathExtension().lastPathComponent ?? "")
        }
    }

    @Test("받을 윈도우가 다른 데스크탑에 있으면 화면이 한 번 옮겨 간 뒤에 온 차례대로 탭이 된다")
    func travelling() throws {
        defer { end() }
        let (first, own) = try away()
        let more = try ["나", "다", "라"].map { try open("\($0).hwpx") }
        for one in more { arrive(one, own) }
        #expect(names(first) == ["가"] && own.shown.isEmpty && own.trips == [window(first)], "옮겨 가기 전에 보이면 지금 데스크탑에 따로 뜬다")
        #expect(Tabs.shown() == [window(first)], "아직 보이지 않은 것은 윈도우로 세지 않고 통합하지도 않는다")
        // 다른 데스크탑을 지나가는 중이다.
        own.tell()
        #expect(own.shown.isEmpty)
        own.arrive()
        #expect(names(first) == ["가", "나", "다", "라"] && shown(first) == "라" && own.shown == ["나", "다", "라"] && own.trips.count == 1)
        // 다 보인 뒤에는 바로 열린다.
        arrive(try open("마.hwpx"), own)
        #expect(names(first).last == "마" && own.trips.count == 1)
    }

    @Test("기다리는 동안 닫은 문서는 보이지 않고, 받을 윈도우가 닫히면 알림이 없어도 다른 것을 찾아 그리로 가고, 없으면 따로 열린다")
    func travellingWhileClosing() throws {
        defer { end() }
        let (first, own) = try away()
        let more = try ["나", "다"].map { try open("\($0).hwpx") }
        for one in more { arrive(one, own) }
        more[0].close()
        own.arrive()
        #expect(own.shown == ["다"] && names(first) == ["가", "다"])
        // 받을 것이 닫혔고, 다른 하나는 또 다른 데스크탑에 있다.
        own.isAway = true
        Tabs.patience = 1
        let (other, late) = (try open("라.hwpx"), try open("마.hwpx"))
        front = window(first)
        arrive(late, own)
        for one in [first, more[1]] { one.close() }
        front = window(other)
        wait { own.trips.last === window(other) }
        #expect(own.trips.last === window(other) && own.shown == ["다"], "새로 고른 것에도 옮겨 갈 시간을 준다")
        own.arrive()
        #expect(names(other) == ["라", "마"])
        own.isAway = true
        let alone = try open("바.hwpx")
        arrive(alone, own)
        for one in [other, late] { one.close() }
        front = nil
        wait { own.shown.last == "바" }
        #expect(own.shown.last == "바" && names(alone) == ["바"])
    }

    @Test("기다리는 문서의 옆에 되살린 탭이 붙었으면, 받을 윈도우로 혼자 옮겨 가지 않는다")
    func travellingWhileRestoring() throws {
        defer { end() }
        let (first, own) = try away()
        let (waiting, restored, next) = (try open("나.hwpx"), try open("다.hwpx"), try open("라.hwpx"))
        arrive(waiting, own)
        arrive(next, own)
        Tabs.insert(window(restored), after: window(waiting))
        own.arrive()
        #expect(names(first) == ["가"] && names(waiting) == ["나", "라", "다"] && own.shown == ["나", "라"])
    }

    @Test("화면이 옮겨 가지 않아도 잠시 뒤에는 탭으로 열린다. 큰 파일을 읽느라 앱이 멈춘 동안은 기다린 것으로 치지 않는다")
    func stayingPut() throws {
        defer { end() }
        let (first, own) = try away(patience: 0.2)
        arrive(try open("나.hwpx"), own)
        Thread.sleep(forTimeInterval: 0.4)
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.03))
        #expect(own.shown.isEmpty)
        wait { !own.shown.isEmpty }
        #expect(names(first) == ["가", "나"] && shown(first) == "나" && own.isAway)
    }

    @Test("윈도우는 화면이 옮겨 간 뒤에 보이고 첫 화면은 그때 닫힌다. 기다리는 문서를 또 열어도, 그사이 설정을 바꿔도 하나다. 새 윈도우로 열기로 했으면 옮겨 가지 않는다")
    func appearing() throws {
        defer { end() }
        let (first, own) = try away()
        let (second, alone) = (try open("나.hwpx"), try open("다.hwpx"))
        defer { for one in [second, alone] { window(one).orderOut(nil) } }
        var told = 0
        DocumentController.onShow = { told += 1 }
        second.showWindows()
        controller(second).preferences.opensTabs = false
        second.showWindows()
        #expect(!window(second).isVisible && names(first) == ["가"] && !controller(second).isPlaced && told == 0)
        own.arrive()
        #expect(window(second).isVisible && names(first) == ["가", "나"] && shown(first) == "나" && told == 1)
        own.isAway = true
        controller(alone).preferences.opensTabs = false
        alone.showWindows()
        #expect(window(alone).isVisible && names(alone) == ["다"] && own.trips.count == 1 && told == 2)
    }

    @Test("기다리는 문서가 저장 시점으로 복귀하면 새 윈도우가 그 차례를 이어받는다")
    func travellingWhileReplacing() throws {
        defer { end() }
        let (first, own) = try away()
        let second = try open("나.hwpx")
        defer { window(second).orderOut(nil) }
        second.showWindows()
        let before = window(second)
        try second.revert(toContentsOf: try #require(second.fileURL), ofType: DocumentController.type)
        #expect(window(second) !== before && !window(second).isVisible)
        // 받을 문서가 복귀해도 새 윈도우로 온 글쇠를 받지 않는다.
        try first.revert(toContentsOf: try #require(first.fileURL), ofType: DocumentController.type)
        front = window(first)
        #expect(Tabs.ignores(try key("q", 0x0C, to: first), for: window(first)))
        own.arrive()
        #expect(window(second).isVisible && names(first) == ["가", "나"] && !before.isVisible)
    }

    private func key(_ text: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags = [], to own: NSDocument) throws -> NSEvent { try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window(own).windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code)) }

    @Test("화면이 옮겨 가는 동안 친 글쇠는 받을 문서를 고치지 않는다. 다 옮겨 왔거나 열던 문서가 닫히면 다시 받는다")
    func typingAhead() throws {
        defer { end() }
        let (first, own) = try away()
        let before = text(first)
        try controller(first).session.select(from: "s1/p1@0", to: "s1/p1@1")
        let second = try open("나.hwpx")
        defer { window(second).orderOut(nil) }
        second.showWindows()
        window(first).makeFirstResponder(controller(first).pageView)
        for (text, code) in [("q", 0x0C), ("\r", 0x24)] as [(String, UInt16)] { window(first).sendEvent(try key(text, code, to: first)) }
        #expect(try window(first).performKeyEquivalent(with: key("v", 0x09, .command, to: first)), "붙이기도 옛 문서가 받지 않는다")
        #expect(text(first) == before && !first.isDocumentEdited)
        own.arrive()
        #expect(text(first) == before && text(second) == before)
        window(first).sendEvent(try key("x", 0x07, to: first))
        #expect(text(first).contains("x"))
        // 열던 문서가 닫히면 기다릴 것이 없다.
        own.isAway = true
        let third = try open("다.hwpx")
        front = window(first)
        third.showWindows()
        third.close()
        window(first).sendEvent(try key("z", 0x06, to: first))
        #expect(text(first).contains("xz"))
        own.arrive()
    }

    /// 묶음은 macOS가 쥐므로, 우리가 따로 적어 둔 차례와 한 걸음마다 견준다. 한 씨앗에 10초쯤 걸린다. 더 돌리려면 `DOOCOM_SEEDS=20`.
    @Test("열고 닫고 떼고 합치고 옮기고 치는 무작위 차례에서, 걸음마다 묶음과 차례와 고른 탭과 문서의 내용이 맞다. 문서가 아닌 탭 하나가 섞여 있어도 같다", arguments: ProcessInfo.processInfo.environment["DOOCOM_SEEDS"].map { (1...(UInt64($0) ?? 1)).map { $0 } } ?? [2])
    func wandering(_ seed: UInt64) throws {
        defer { end() }
        struct Group { var all: [Int]; var shown: Int }
        struct Paper { var text: String; var recorded: UInt64; var isEdited: Bool }
        var random = Seeded(state: seed)
        var (groups, papers, next): ([Group], [Int: Paper], Int) = ([], [:], 0)
        var kept: [Int: HancomDocument] = [:]
        // 문서가 아닌 구성원. 번호는 -1이다.
        let guest = Guest()
        others = [guest]
        groups = [Group(all: [-1], shown: -1)]
        func windowOf(_ id: Int) -> NSWindow { kept[id].map(window) ?? guest.window! }
        func seen(_ id: Int) -> Paper { Paper(text: text(kept[id]!), recorded: controller(kept[id]!).session.recorded, isEdited: kept[id]!.isDocumentEdited) }
        func leave(_ id: Int) -> Int {
            let at = groups.firstIndex { $0.all.contains(id) }!
            let place = groups[at].all.firstIndex(of: id)!
            groups[at].all.remove(at: place)
            // 고른 탭이 빠지면 macOS는 그 자리의 것을, 마지막이었으면 앞의 것을 고른다.
            if groups[at].shown == id, !groups[at].all.isEmpty { groups[at].shown = groups[at].all[min(place, groups[at].all.count - 1)] }
            return at
        }
        var steps: [String] = []
        for number in 0..<200 {
            let ids = groups.flatMap(\.all)
            let id = ids.randomElement(using: &random)
            // 닫고 치고 복귀하고 모습을 바꾸는 것은 문서만 한다.
            let paper = ids.filter { $0 >= 0 }.randomElement(using: &random)
            let kind = ids.count < 5 ? 0 : Int.random(in: 0..<11, using: &random)
            switch kind {
            case 0 where ids.count < 8:
                let own = try open("\(next).hwpx")
                kept[next] = own
                if let at = groups.indices.randomElement(using: &random), Bool.random(using: &random) {
                    front = windowOf(groups[at].shown)
                    show(own)
                    groups[at].all.insert(next, at: groups[at].all.firstIndex(of: groups[at].shown)! + 1)
                    groups[at].shown = next
                } else { groups.append(Group(all: [next], shown: next)) }
                papers[next] = seen(next)
                steps.append("\(number) 열기 \(next)")
                next += 1
            case 1, 0:
                let id = paper!
                kept[id]!.updateChangeCount(.changeCleared)
                kept[id]!.close()
                documents.removeAll { $0 === kept[id] }
                kept[id] = nil
                papers[id] = nil
                _ = leave(id)
                steps.append("\(number) 닫기 \(id)")
            case 2:
                let id = id!
                let had = groups.first { $0.all.contains(id) }!.all.count
                #expect(Tabs.detach(windowOf(id)) == (had > 1))
                if had > 1 {
                    _ = leave(id)
                    groups.append(Group(all: [id], shown: id))
                }
                steps.append("\(number) 떼기 \(id)")
            case 3, 4:
                // 차례를 바꾸거나 다른 묶음의 아무 자리에나 넣는다.
                let (id, host) = (id!, ids.randomElement(using: &random)!)
                if id == host, groups.first(where: { $0.all.contains(id) })!.all.count < 2 { continue }
                let isSame = groups.first { $0.all.contains(host) }!.all.contains(id)
                let shown = groups.first { $0.all.contains(host) }!.shown
                let from = leave(id)
                let at = isSame ? from : groups.firstIndex { $0.all.contains(host) }!
                let place = Int.random(in: 0...groups[at].all.count, using: &random)
                Tabs.insert(windowOf(id), at: place, with: windowOf(host))
                groups[at].all.insert(id, at: place)
                if isSame { groups[from].shown = shown }
                steps.append("\(number) \(id)를 \(host)의 \(place)번째로")
            case 5, 6:
                let at = groups.indices.randomElement(using: &random)!
                let (own, way) = (groups[at], Bool.random(using: &random) ? 1 : -1)
                // 문서에서는 문서끼리 돈다. 문서가 하나면 명령이 꺼져 있어 그대로다. 문서가 아닌 탭에는 이 명령이 없다.
                let turn = own.shown < 0 ? own.all : own.all.filter { $0 >= 0 }
                if let shown = kept[own.shown] {
                    controller(shown).refreshNow()
                    controller(shown).perform(way > 0 ? "window.tab.next" : "window.tab.previous")
                } else { Tabs.step(from: windowOf(own.shown), by: way) }
                groups[at].shown = turn[(turn.firstIndex(of: own.shown)! + way + turn.count) % turn.count]
                steps.append("\(number) 탭 \(way)")
            case 7:
                type("\(number)", kept[paper!]!)
                papers[paper!] = seen(paper!)
                #expect(papers[paper!]!.text.contains("\(number)") && papers[paper!]!.isEdited && papers[paper!]!.recorded > 0)
                steps.append("\(number) \(paper!)에 치기")
            case 8:
                // 저장한 데로 돌아간다. 창이 새것이 되어도 자리는 그대로다.
                let own = kept[paper!]!
                try own.revert(toContentsOf: try #require(own.fileURL), ofType: DocumentController.type)
                own.updateChangeCount(.changeCleared)
                own.recovery = nil
                papers[paper!] = seen(paper!)
                #expect(papers[paper!]!.recorded == 0 && !papers[paper!]!.isEdited)
                steps.append("\(number) \(paper!) 복귀")
            case 9:
                controller(kept[paper!]!).setOptions({ var own = $0; own.sidebar.toggle(); return own }(controller(kept[paper!]!).options))
                steps.append("\(number) \(paper!)의 사이드바")
            default:
                let host = groups.indices.randomElement(using: &random)!
                guard Int.random(in: 0..<4, using: &random) == 0 else { continue }
                let shown = groups[host].shown
                Tabs.merge(into: windowOf(shown))
                // 묶음마다 앞에 보이는 문서를 연 차례로, 묶음 안의 차례는 그대로 뒤에 온다.
                let order = documents.compactMap { own in kept.first { $0.value === own }?.key } + [-1]
                // 문서가 아닌 탭이 앞이면 그 묶음에서 가장 먼저 연 문서의 차례다.
                func turn(_ own: Group) -> Int { order.firstIndex(of: own.shown >= 0 ? own.shown : order.first { own.all.contains($0) }!)! }
                let others = groups.enumerated().filter { $0.offset != host }.map(\.element).sorted { turn($0) < turn($1) }
                groups = [Group(all: groups[host].all + others.flatMap(\.all), shown: shown)]
                steps.append("\(number) 모두 합치기")
            }
            groups.removeAll { $0.all.isEmpty }
            for own in groups {
                let told = "씨앗 \(seed): \(steps.suffix(8).joined(separator: " → "))"
                let first = windowOf(own.all[0])
                try #require(Tabs.all(with: first) == own.all.map(windowOf), "\(told)")
                try #require(own.all.filter { Tabs.isShown(windowOf($0)) } == [own.shown], "\(told)")
                try #require(Set(own.all.map { windowOf($0).member!.options.sidebar }).count == 1, "\(told)")
                for id in own.all where id >= 0 {
                    let (now, paper) = (seen(id), papers[id]!)
                    try #require(now.text == paper.text && now.recorded == paper.recorded && now.isEdited == paper.isEdited, "\(told): \(id) \(now) \(paper)")
                    controller(kept[id]!).refreshNow()
                    try #require(controller(kept[id]!).state.tabs == own.all.filter { $0 >= 0 }.count && controller(kept[id]!).state.windows == groups.count, "\(told)")
                }
            }
        }
        #expect(steps.count > 150)
    }

    @Test("저장하지 않은 문서가 든 윈도우를 닫을 때, 두 번째에서 취소하면 아무것도 닫히지 않는다. 빨간 단추는 모두를, ⌘W는 지금 문서만 닫는다")
    func closing() throws {
        defer { end() }
        let all = try ["가", "나", "다"].map { try open("\($0).hwpx") }
        all.forEach(show)
        // 떠 있는 모양 창이 있으면 그 문서로 가서 먼저 정하게 하고, 다른 것도 닫지 않는다.
        controller(all[1]).present(.charShape)
        Closing.start(.window, at: window(all[0]))
        #expect(all.allSatisfy { !$0.windowControllers.isEmpty } && names(all[0]) == ["가", "나", "다"])
        controller(all[1]).dialog?.close()
        // 앞의 것에는 저장하지 않겠다고 하고 둘째에서 취소한다.
        for own in all { type("고친 글", own) }
        Tabs.select(window(all[2]))
        func answer(_ own: NSDocument, _ titles: [String]) throws {
            wait { window(own).attachedSheet != nil }
            let sheet = try #require(window(own).attachedSheet, "묻지 않는다")
            #expect(Tabs.isShown(window(own)), "무슨 문서를 묻는지 보인다")
            try #require(sheet.contentView?.descendants(NSButton.self).first { titles.contains($0.title) }, "\(sheet.contentView?.descendants(NSButton.self).map(\.title) ?? [])").performClick(nil)
            wait { window(own).attachedSheet == nil }
        }
        Closing.start(.window, at: window(all[0]))
        try answer(all[0], ["저장 안 함", "Don’t Save", "Don't Save"])
        try answer(all[1], ["취소", "Cancel"])
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.1))
        #expect(all.allSatisfy { !$0.windowControllers.isEmpty && $0.isDocumentEdited && text($0).contains("고친 글") } && names(all[0]) == ["가", "나", "다"] && window(all[2]).attachedSheet == nil)
        all.forEach { $0.updateChangeCount(.changeCleared) }
        // 고치지 않은 것들은 묻지 않고 함께 닫힌다.
        let more = try ["라", "마"].map { try open("\($0).hwpx") }
        front = nil
        more.forEach(show)
        #expect(names(more[0]) == ["라", "마"])
        window(more[1]).performClose(nil)
        #expect(more[1].windowControllers.isEmpty && !more[0].windowControllers.isEmpty)
        // 저장 안 함에 답한 뒤 되돌려도 다시 묻는다.
        type("또", all[0])
        let mark = all[0].mark
        controller(all[0]).pageView.undo(nil)
        #expect(all[0].mark != mark)
        all.forEach { $0.updateChangeCount(.changeCleared) }
        window(all[0]).standardWindowButton(.closeButton)?.performClick(nil)
        #expect(all.allSatisfy { $0.windowControllers.isEmpty } && !more[0].windowControllers.isEmpty)
    }

    @Test("탭이 둘 이상이면 ⌃⇥가 초점이 어디에 있든 탭을 바꾸고, 하나면 본문의 것이다. 떠나는 문서의 조합하던 글자는 그 문서에 들어간다")
    func keys() throws {
        defer { end() }
        let one = try open("가.hwpx")
        show(one)
        func press(_ own: NSDocument, _ flags: NSEvent.ModifierFlags = .control) throws -> Bool {
            controller(own).refreshNow()
            let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil, characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 0x30))
            return window(own).performKeyEquivalent(with: event)
        }
        window(one).makeFirstResponder(controller(one).pageView)
        #expect(try !press(one))
        let two = try open("나.hwpx")
        show(two)
        for stop in [controller(two).pageView, controller(two).workspace.sidebar.find.subviews.first?.descendants(NSTextField.self).first ?? controller(two).workspace] as [NSView] {
            window(two).makeFirstResponder(stop)
            #expect(try press(two) && shown(one) == "가")
            #expect(try press(one, [.control, .shift]) && shown(one) == "나")
        }
        // 그냥 ⇥는 그대로다.
        #expect(try !press(two, []))
        let page = controller(two).pageView
        page.setMarkedText("쀍", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(try press(two) && !page.hasMarkedText())
        #expect(controller(two).session.paragraphs.contains { $0.text.contains("쀍") } && !controller(one).session.paragraphs.contains { $0.text.contains("쀍") })
        // 메뉴에도 글쇠가 보이고, 탭이 하나면 꺼진다.
        let item = MainMenu.item(CommandTable["window.tab.next"], keymap: Keymap())
        #expect(item.keyEquivalent == "\t" && item.keyEquivalentModifierMask == .control)
        controller(one).refreshNow()
        #expect(controller(one).validateMenuItem(item))
        Tabs.detach(window(one))
        controller(one).refreshNow()
        #expect(!controller(one).validateMenuItem(item))
    }

    @Test("창틀의 모습은 묶음이 함께 바뀌고 설정에는 사람이 바꾼 것만 적힌다. 배율과 두컴 AI와 속성 패널은 문서의 것이다")
    func sharing() throws {
        defer { end() }
        let (one, two) = (try open("가.hwpx"), try open("나.hwpx"))
        controller(two).change { ($0.sidebar, $0.ribbonOpen) = (false, false) }
        show(one)
        let before = controller(one).preferences.view
        show(two)
        #expect(controller(two).options.sidebar && controller(two).options.ribbonOpen && controller(one).preferences.view == before, "받는 쪽을 따른다")
        controller(two).change { ($0.layout, $0.sidebar, $0.assist, $0.inspector) = (.compact, false, true, true) }
        #expect(controller(one).options.layout == .compact && !controller(one).options.sidebar && !controller(one).options.assist)
        controller(two).pageView.setZoom(2)
        #expect(controller(one).pageView.zoom != 2)
        // 묶음을 따라 저절로 된 크기는 새 윈도우의 기본값에 적지 않고, 사람이 바꾼 것은 되돌린 것까지 적는다.
        window(two).orderBack(nil)
        defer { window(two).orderOut(nil) }
        func resize(_ width: CGFloat) { window(two).setContentSize(NSSize(width: width, height: 700)); controller(two).keepSize() }
        resize(1000)
        let usual = controller(two).preferences.windowSize
        #expect(usual?.width == 1000)
        resize(1300)
        resize(1000)
        #expect(controller(two).preferences.windowSize == usual)
        // 떼면 떠난 쪽의 모습 그대로다.
        controller(one).preferences.windowSize = CGSize(width: 900, height: 600)
        Tabs.detach(window(one))
        controller(one).keepSize()
        #expect(controller(one).preferences.windowSize?.width == 900)
        window(one).orderOut(nil)
        controller(two).change { $0.sidebar = true }
        #expect(!controller(one).options.sidebar)
    }

    @Test("여러 파일을 함께 열 때 AppKit이 우리에게 차례를 맡기는 길로 받는다")
    func opening() {
        defer { end() }
        // `application(_:open:)`이 있으면 `openFiles`는 불리지 않고, 그 함수도 NSDocument의 파일에는 불리지 않는다.
        #expect(AppDelegate.instancesRespond(to: #selector(NSApplicationDelegate.application(_:openFiles:))))
        #expect(!AppDelegate.instancesRespond(to: #selector(NSApplicationDelegate.application(_:open:))))
    }

    @Test("앱을 다시 켜 윈도우를 되살리면 묶음과 차례와 고른 탭이 돌아온다")
    func restoring() throws {
        defer { end() }
        let all = try ["가", "나", "다", "라"].map { try open("\($0).hwpx") }
        for own in all[..<3] { show(own) }
        Tabs.select(window(all[1]))
        let kept = try all.map { own in
            let coder = NSKeyedArchiver(requiringSecureCoding: false)
            controller(own).encodeRestorableState(with: coder)
            coder.finishEncoding()
            return (own.fileURL!, coder.encodedData)
        }
        for own in all { own.close() }
        documents = []
        // macOS는 아무 차례로나 되살린다.
        for (url, data) in kept.reversed() {
            let own = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
            own.recovery = nil
            own.makeWindowControllers()
            documents.append(own)
            let decoder = try NSKeyedUnarchiver(forReadingFrom: data)
            decoder.requiresSecureCoding = false
            controller(own).restoreState(with: decoder)
        }
        // 묶기 전에 복구본이 하나를 갈음했다. 닫힌 윈도우가 아니라 새 윈도우가 묶인다.
        let (old, replaced) = (documents[2], try open("나 (복구).hwpx"))
        Tabs.replace(window(old), with: window(replaced))
        old.close()
        documents.removeLast()
        documents[2] = replaced
        // 파일을 열며 켜서, 그 문서가 되살린 것의 옆 탭으로 먼저 자리를 잡았다.
        let new = try ["새것 1", "새것 2", "새것 3"].map { try open("\($0).hwpx") }
        for own in new { Tabs.insert(window(own), after: Tabs.all(with: window(documents[2])).last!) }
        Tabs.select(window(new[2]))
        Tabs.rejoin()
        #expect(names(documents[3]).filter { !$0.hasPrefix("새것") } == ["가", "나 (복구)", "다"] && names(documents[3]).filter { $0.hasPrefix("새것") } == ["새것 1", "새것 2", "새것 3"], "\(names(documents[3]))")
        #expect(shown(new[2]) == "새것 3" && names(documents[0]) == ["라"])
        // 묶은 뒤에 앞으로 꺼내는 것은 지금 데스크탑의 것이다. 새 문서를 받을 만한 것이 다른 데스크탑에 있어도 화면이 옮겨 가지 않는다.
        let (away, here) = (window(documents[0]), window(try open("여기.hwpx")))
        Tabs.candidates = { [away, here] }
        Tabs.standing = { Tabs.Standing(isHere: $0 !== away) }
        defer { for own in [away, here] { own.orderOut(nil) } }
        Tabs.remember(window(new[0]), in: "가", at: 0, isShown: true)
        Tabs.rejoin()
        #expect(here.isVisible && !away.isVisible)
        here.orderOut(nil)
        // 파일을 열며 켜서 화면이 옮겨 가는 중이면 지금 데스크탑의 것으로 붙잡지 않는다.
        Tabs.travel = { _ in }
        Tabs.place(window(new[1])) { _ in }
        Tabs.remember(window(new[0]), in: "가", at: 0, isShown: true)
        Tabs.rejoin()
        #expect(!here.isVisible)
        Tabs.standing = { _ in Tabs.Standing() }
        NSWorkspace.shared.notificationCenter.post(name: NSWorkspace.activeSpaceDidChangeNotification, object: nil)
        documents.removeLast().close()
        // 새로 연 것이 없으면 보던 탭이다.
        for own in new { own.close() }
        documents.removeLast(3)
        #expect(names(documents[3]) == ["가", "나 (복구)", "다"])
    }

    @Test("새 판으로 다시 켤 때 묶음과 차례와 고른 탭을 적고, 0.4.1이 적은 것은 문서마다 따로 연다")
    func remembering() throws {
        defer { end() }
        let name = "doocom-tabs-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        let opening = Leaving.open
        defer { store.removePersistentDomain(forName: name); Leaving.open = opening }
        var groups: [Leaving.Group] = []
        Leaving.open = { own, then in groups = own; then() }
        let all = try ["가", "나", "다", "라"].map { try open("\($0).hwpx") }
        for own in all[..<3] { show(own) }
        Tabs.select(window(all[1]))
        let files = all.map { $0.fileURL! }
        let leaving = Leaving(store: store)
        leaving.documents = { all.filter { !$0.windowControllers.isEmpty } }
        leaving.close()
        #expect(all.allSatisfy { $0.windowControllers.isEmpty })
        leaving.write()
        Leaving(store: store).reopen()
        #expect(groups == [Leaving.Group(files: Array(files[..<3]), selected: files[1]), Leaving.Group(files: [files[3]], selected: files[3])])
        // 고른 탭이 저장한 적 없는 문서였으면 고른 파일이 없다.
        store.set([files[0].path], forKey: "reopenAfterUpdate")
        store.set([["files": [files[0].path], "selected": ""]], forKey: "reopenTabsAfterUpdate")
        Leaving(store: store).reopen()
        #expect(groups == [Leaving.Group(files: [files[0]], selected: nil)])
        store.set(files.map(\.path), forKey: "reopenAfterUpdate")
        Leaving(store: store).reopen()
        #expect(groups == files.map { Leaving.Group(files: [$0], selected: nil) })
    }

    // MARK: 문서가 아닌 구성원

    /// 문서가 아닌 구성원이 맨 앞 자리에서 앞에 보이고, 뒤에 문서들이 있는 묶음
    private func led(_ names: [String]) throws -> (Guest, [HancomDocument]) {
        let guest = Guest()
        others = [guest]
        let all = try names.map { try open("\($0).hwpx") }
        for own in all { Tabs.insert(window(own), after: Tabs.all(with: guest.window!).last!) }
        front = guest.window
        return (guest, all)
    }

    @Test("문서가 아닌 탭이 앞이어도 새 문서는 그 윈도우의 탭이 된다. 다른 데스크탑에서 기다려도, 1초가 지나도 같다")
    func placingBesideGuest() throws {
        defer { end() }
        let (guest, all) = try led(["가", "나"])
        let host = try #require(guest.window)
        #expect(Tabs.isShown(host) && Tabs.shown() == [host] && Tabs.receiver === host)
        show(try open("다.hwpx"))
        #expect(names(all[0]) == ["", "다", "가", "나"] && shown(all[0]) == "다")
        controller(all[0]).refreshNow()
        #expect(controller(all[0]).state.tabs == 3 && controller(all[0]).state.windows == 1)
        let own = Desktops()
        Tabs.standing = { _ in Tabs.Standing(isHere: !own.isAway) }
        Tabs.travel = { own.trips.append($0) }
        for (name, patience) in [("라", 60), ("마", 0.05)] as [(String, TimeInterval)] {
            own.isAway = true
            Tabs.patience = patience
            Tabs.select(host)
            front = host
            let calls = guest.calls.count
            arrive(try open("\(name).hwpx"), own)
            #expect(own.trips.last === host && own.shown.last != name)
            if patience > 1 { own.arrive() } else { wait { own.shown.last == name } }
            #expect(own.shown.last == name && names(all[0])[1] == name && shown(all[0]) == name)
            #expect(guest.calls[calls...].contains("leave") && guest.calls[calls...].contains("followPanels false"), "떠난다는 것을 안다")
        }
        // 혼자 있는 윈도우도 받는다.
        let alone = Guest()
        others.append(alone)
        (front, own.isAway) = (alone.window, false)
        let last = try open("바.hwpx")
        show(last)
        #expect(names(last) == ["", "바"] && Tabs.shown().count == 2)
    }

    @Test("문서가 아닌 탭이 앞인 묶음에서 저장 시점으로 복귀하거나 복구본이 갈음하면 그 자리를 이어받고, 그 탭은 앞에 남는다")
    func replacingBesideGuest() throws {
        defer { end() }
        let (guest, all) = try led(["가", "나", "다"])
        let host = try #require(guest.window)
        try all[1].revert(toContentsOf: try #require(all[1].fileURL), ofType: DocumentController.type)
        #expect(names(all[0]) == ["", "가", "나", "다"] && Tabs.isShown(host))
        let copy = try open("가 (복구).hwpx")
        Tabs.replace(window(all[0]), with: window(copy))
        all[0].close()
        #expect(names(copy) == ["", "가 (복구)", "나", "다"] && Tabs.isShown(host))
        controller(copy).refreshNow()
        #expect(controller(copy).state.tabs == 3)
    }

    @Test("윈도우를 닫으면 문서가 아닌 탭도 함께 닫히고, 탭 하나나 다른 탭만 닫으면 남는다. 저장할지 묻는 동안에도 무엇을 닫으려던 것인지 잊지 않는다")
    func closingBesideGuest() throws {
        defer { end() }
        let (guest, all) = try led(["가", "나", "다"])
        let host = try #require(guest.window)
        func answer(_ own: NSDocument, _ titles: [String]) throws {
            let asked = window(own)
            wait { asked.attachedSheet != nil }
            let sheet = try #require(asked.attachedSheet, "묻지 않는다")
            try #require(sheet.contentView?.descendants(NSButton.self).first { titles.contains($0.title) }).press()
            wait { asked.attachedSheet == nil }
        }
        Closing.start(.otherTabs, at: window(all[1]))
        #expect(names(all[1]) == ["", "나"] && all[0].windowControllers.isEmpty && all[2].windowControllers.isEmpty)
        // 윈도우를 닫으며 한 문서를 묻는 동안에도 다른 탭 하나는 ⌘W로 닫힌다.
        let beside = try open("옆.hwpx")
        Tabs.insert(window(beside), after: window(all[1]))
        type("고친 글", all[1])
        Closing.start(.window, at: host)
        window(beside).performClose(nil)
        #expect(beside.windowControllers.isEmpty && !all[1].windowControllers.isEmpty)
        try answer(all[1], ["취소", "Cancel"])
        // 물은 뒤에 답해도 ⌘W는 그 탭 하나다.
        type("고친 글", all[1])
        window(all[1]).performClose(nil)
        // 같은 것을 또 닫으려 하면 묻던 것을 보일 뿐이다.
        Closing.start(.window, at: window(all[1]))
        try answer(all[1], ["저장 안 함", "Don’t Save", "Don't Save"])
        wait { all[1].windowControllers.isEmpty }
        #expect(all[1].windowControllers.isEmpty && Tabs.all(with: host) == [host] && !guest.calls.contains("close"))
        // 문서가 없어 물을 것이 없어도 윈도우는 닫힌다.
        let last = try open("라.hwpx")
        Tabs.insert(window(last), after: host)
        host.orderBack(nil)
        type("고친 글", last)
        Closing.start(.window, at: host)
        try answer(last, ["취소", "Cancel"])
        #expect(names(last) == ["", "라"] && !guest.calls.contains("close"))
        last.updateChangeCount(.changeCleared)
        Closing.start(.window, at: host)
        #expect(last.windowControllers.isEmpty && !host.isVisible && guest.calls.filter { $0 == "close" }.count == 1)
        host.orderBack(nil)
        Closing.start(.window, at: host)
        #expect(!host.isVisible)
    }

    @Test("탭의 목록에서 놓은 자리는 문서끼리 센 것이다")
    func droppingBesideGuest() throws {
        defer { end() }
        let (guest, all) = try led(["가", "나", "다"])
        for (from, index, wanted) in [(2, 0, ["", "다", "가", "나"]), (2, 3, ["", "가", "나", "다"])] {
            TabDrag.begin(window(all[from]), at: .zero)
            #expect(TabDrag.drop(into: guest.window!, at: index))
            TabDrag.end(at: .zero, wasTaken: true)
            #expect(names(all[0]) == wanted)
        }
    }
}
