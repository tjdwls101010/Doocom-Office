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
    private let old = (Tabs.windows, Tabs.front, NSWindow.allowsAutomaticWindowTabbing)

    init() {
        _ = NSApplication.shared
        NSWindow.allowsAutomaticWindowTabbing = false
        Tabs.windows = { [unowned self] in MainActor.assumeIsolated { self.documents.compactMap { $0.windowControllers.first?.window } } }
        Tabs.front = { [unowned self] in MainActor.assumeIsolated { self.front } }
    }

    /// 시험마다 끝에 부른다. `deinit`은 다음 시험이 시작한 뒤에 돌 수 있다.
    private func end() {
        for own in documents { own.close() }
        (Tabs.windows, Tabs.front, NSWindow.allowsAutomaticWindowTabbing) = old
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
        Tabs.place(window(own))
        Tabs.select(window(own))
        front = window(own)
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

    /// 묶음은 macOS가 쥐므로, 우리가 따로 적어 둔 차례와 한 걸음마다 견준다. 한 씨앗에 10초쯤 걸린다. 더 돌리려면 `DOOCOM_SEEDS=20`.
    @Test("열고 닫고 떼고 합치고 옮기고 치는 무작위 차례에서, 걸음마다 묶음과 차례와 고른 탭과 문서의 내용이 맞다", arguments: ProcessInfo.processInfo.environment["DOOCOM_SEEDS"].map { (1...(UInt64($0) ?? 1)).map { $0 } } ?? [2])
    func wandering(_ seed: UInt64) throws {
        defer { end() }
        struct Group { var all: [Int]; var shown: Int }
        struct Paper { var text: String; var recorded: UInt64; var isEdited: Bool }
        var random = Seeded(state: seed)
        var (groups, papers, next): ([Group], [Int: Paper], Int) = ([], [:], 0)
        var kept: [Int: HancomDocument] = [:]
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
            let kind = ids.count < 5 ? 0 : Int.random(in: 0..<11, using: &random)
            switch kind {
            case 0 where ids.count < 8:
                let own = try open("\(next).hwpx")
                kept[next] = own
                if let at = groups.indices.randomElement(using: &random), Bool.random(using: &random) {
                    front = window(kept[groups[at].shown]!)
                    show(own)
                    groups[at].all.insert(next, at: groups[at].all.firstIndex(of: groups[at].shown)! + 1)
                    groups[at].shown = next
                } else { groups.append(Group(all: [next], shown: next)) }
                papers[next] = seen(next)
                steps.append("\(number) 열기 \(next)")
                next += 1
            case 1, 0:
                let id = id!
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
                #expect(Tabs.detach(window(kept[id]!)) == (had > 1))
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
                Tabs.insert(window(kept[id]!), at: place, with: window(kept[host]!))
                groups[at].all.insert(id, at: place)
                if isSame { groups[from].shown = shown }
                steps.append("\(number) \(id)를 \(host)의 \(place)번째로")
            case 5, 6:
                let at = groups.indices.randomElement(using: &random)!
                let (own, way) = (groups[at], Bool.random(using: &random) ? 1 : -1)
                controller(kept[own.shown]!).refreshNow()
                if own.all.count > 1 { controller(kept[own.shown]!).perform(way > 0 ? "window.tab.next" : "window.tab.previous") }
                groups[at].shown = own.all[(own.all.firstIndex(of: own.shown)! + way + own.all.count) % own.all.count]
                steps.append("\(number) 탭 \(way)")
            case 7:
                type("\(number)", kept[id!]!)
                papers[id!] = seen(id!)
                #expect(papers[id!]!.text.contains("\(number)") && papers[id!]!.isEdited && papers[id!]!.recorded > 0)
                steps.append("\(number) \(id!)에 치기")
            case 8:
                // 저장한 데로 돌아간다. 창이 새것이 되어도 자리는 그대로다.
                let own = kept[id!]!
                try own.revert(toContentsOf: try #require(own.fileURL), ofType: DocumentController.type)
                own.updateChangeCount(.changeCleared)
                own.recovery = nil
                papers[id!] = seen(id!)
                #expect(papers[id!]!.recorded == 0 && !papers[id!]!.isEdited)
                steps.append("\(number) \(id!) 복귀")
            case 9:
                controller(kept[id!]!).setOptions({ var own = $0; own.sidebar.toggle(); return own }(controller(kept[id!]!).options))
                steps.append("\(number) \(id!)의 사이드바")
            default:
                let host = groups.indices.randomElement(using: &random)!
                guard Int.random(in: 0..<4, using: &random) == 0 else { continue }
                let shown = groups[host].shown
                Tabs.merge(into: window(kept[shown]!))
                // 묶음마다 앞에 보이는 문서를 연 차례로, 묶음 안의 차례는 그대로 뒤에 온다.
                let order = documents.compactMap { own in kept.first { $0.value === own }?.key }
                let others = groups.enumerated().filter { $0.offset != host }.map(\.element).sorted { order.firstIndex(of: $0.shown)! < order.firstIndex(of: $1.shown)! }
                groups = [Group(all: groups[host].all + others.flatMap(\.all), shown: shown)]
                steps.append("\(number) 모두 합치기")
            }
            groups.removeAll { $0.all.isEmpty }
            for own in groups {
                let told = "씨앗 \(seed): \(steps.suffix(8).joined(separator: " → "))"
                let first = window(kept[own.all[0]]!)
                try #require(Tabs.all(with: first) == own.all.map { window(kept[$0]!) }, "\(told)")
                try #require(own.all.filter { Tabs.isShown(window(kept[$0]!)) } == [own.shown], "\(told)")
                try #require(Set(own.all.map { controller(kept[$0]!).options.sidebar }).count == 1, "\(told)")
                for id in own.all {
                    let (now, paper) = (seen(id), papers[id]!)
                    try #require(now.text == paper.text && now.recorded == paper.recorded && now.isEdited == paper.isEdited, "\(told): \(id) \(now) \(paper)")
                    controller(kept[id]!).refreshNow()
                    try #require(controller(kept[id]!).state.tabs == own.all.count && controller(kept[id]!).state.windows == groups.count, "\(told)")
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
        Tabs.close(Tabs.all(with: window(all[0])))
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
        Tabs.close(Tabs.all(with: window(all[0])))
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
}
