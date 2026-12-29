import AppKit
import Testing
@testable import DoocomApp
@testable import DoocomKit

/// 파일 메뉴의 복제·이름 변경·이동·복귀와, 다시 켰을 때 보던 자리
@MainActor
@Suite(.serialized)
struct FileMenuTests {
    private func open(_ name: String = "보고서.hwpx") throws -> (HancomDocument, DocumentWindowController, URL) {
        let url = try temporaryFolder().appending(path: name)
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
        let document = try HancomDocument(contentsOf: url, ofType: DocumentController.type)
        document.recovery = nil
        document.makeWindowControllers()
        return (document, try window(document), url)
    }

    private func window(_ document: NSDocument) throws -> DocumentWindowController { try #require(document.windowControllers.first as? DocumentWindowController) }
    private func type(_ text: String, _ window: DocumentWindowController) { window.pageView.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0)) }
    private func text(_ url: URL) throws -> String { try EngineSession(opening: url).paragraphs.map(\.text).joined(separator: "\n") }
    private func wait(until isDone: () -> Bool) { for _ in 0..<200 where !isDone() { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01)) } }

    @Test("복제는 화면에 보이는 내용의 저장한 적 없는 새 문서이고, 원본과 원본 파일은 그대로다")
    func duplicating() throws {
        let (document, own, url) = try open()
        let before = try Data(contentsOf: url)
        type("고친 글", own)
        own.pageView.setMarkedText("하", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        let copy = try #require(try document.duplicate() as? HancomDocument)
        defer { copy.close(); document.close() }
        copy.recovery = nil
        let twin = try window(copy)
        #expect(copy.fileURL == nil && copy.isDocumentEdited && copy.displayName == "보고서 사본")
        #expect(twin.session.paragraphs.map(\.text) == own.session.paragraphs.map(\.text) && twin.session.paragraphs.contains { $0.text.contains("고친 글하") })
        #expect(twin.session.state?.canUndo == false && twin.session.state?.modified == true && twin.session.pageCount == own.session.pageCount)
        // 서로 남이다.
        type("사본에만 ", twin)
        #expect(!own.session.paragraphs.contains { $0.text.contains("사본에만") })
        #expect(try Data(contentsOf: url) == before)
        // 처음 저장은 새 자리에 한다.
        let place = url.deletingLastPathComponent().appending(path: "보고서 사본.hwpx")
        var failure: Error?
        copy.save(to: place, ofType: DocumentController.type, for: .saveAsOperation) { failure = $0 }
        #expect(failure == nil && copy.fileURL == place)
        #expect(try text(place).contains("사본에만") && Data(contentsOf: url) == before)
    }

    @Test("옮기거나 이름을 바꾼 뒤의 ⌘S는 새 자리에 쓴다")
    func moving() async throws {
        let (document, own, url) = try open()
        defer { document.close() }
        type("옮기기 전 ", own)
        let place = url.deletingLastPathComponent().appending(path: "새 이름.hwpx")
        try await document.move(to: place)
        #expect(document.fileURL?.lastPathComponent == "새 이름.hwpx" && !FileManager.default.fileExists(atPath: url.path))
        type("옮긴 뒤 ", own)
        document.save(nil)
        for _ in 0..<100 where document.isDocumentEdited { try await Task.sleep(for: .milliseconds(10)) }
        #expect(!document.isDocumentEdited && !FileManager.default.fileExists(atPath: url.path))
        #expect(try text(place).contains("옮긴 뒤"))
    }

    @Test("제목을 그 자리에서 고치면 파일의 이름이 바뀐다. 확장자는 칸에 없고, Esc는 그만두고, 있는 이름이면 바꾸지 않는다")
    func editingTitle() throws {
        let (document, own, url) = try open()
        defer { document.close() }
        let shown = try #require(own.window as? DocumentWindow)
        // 제목의 글은 창이 화면에 놓인 뒤에 생긴다. 보이지 않는 곳에 둔다.
        shown.setFrameOrigin(NSPoint(x: -4000, y: 0))
        shown.orderBack(nil)
        defer { shown.orderOut(nil) }
        wait { TitleEditor.title(of: shown) != nil }
        let title = try #require(TitleEditor.title(of: shown), "제목의 글을 찾지 못한다")
        func isTitleShown() -> Bool {
            wait { TitleEditor.title(of: shown) != nil }
            return TitleEditor.title(of: shown)?.alphaValue == 1
        }
        func edit(_ name: String, _ key: Selector) throws -> TitleEditor? {
            document.rename(nil)
            let editor = try #require(shown.titleEditor)
            // macOS는 제 글자를 언제든 다시 그린다. 그래도 옛 이름이 칸의 뒤에 겹쳐 보이지 않아야 한다.
            title.alphaValue = 1
            #expect(TitleEditor.title(of: shown) == nil && editor.field.currentEditor() != nil)
            editor.field.stringValue = name
            let text = try #require(editor.field.currentEditor() as? NSTextView)
            #expect(editor.control(editor.field, textView: text, doCommandBy: key))
            return shown.titleEditor
        }
        let (enter, escape) = (#selector(NSResponder.insertNewline(_:)), #selector(NSResponder.cancelOperation(_:)))
        document.rename(nil)
        #expect(shown.titleEditor?.field.stringValue == "보고서", "확장자는 칸 밖이다")
        #expect(try edit("다른 이름", escape) == nil && document.fileURL == url && isTitleShown())
        let folder = url.deletingLastPathComponent()
        try Data("남의 것".utf8).write(to: folder.appending(path: "이미 있음.hwpx"))
        #expect(try edit("이미 있음", enter) != nil, "고칠 수 있게 남는다")
        #expect(own.workspace.status.message?.text.contains("이미 있습니다") == true && document.fileURL == url)
        #expect(try edit("  2027년 계획 ", enter) == nil)
        wait { document.fileURL != url }
        #expect(document.fileURL?.lastPathComponent == "2027년 계획.hwpx" && !FileManager.default.fileExists(atPath: url.path))
        #expect(try Data(contentsOf: folder.appending(path: "이미 있음.hwpx")) == Data("남의 것".utf8))
        #expect(shown.firstResponder === own.pageView && isTitleShown())
        // 고치는 동안 밖에서 그 자리의 파일이 다른 것으로 바뀌었으면, 남의 파일의 이름을 바꾸지 않는다.
        let here = try #require(document.fileURL)
        document.rename(nil)
        let away = folder.appending(path: "치워 둠.hwpx")
        try FileManager.default.moveItem(at: here, to: away)
        try Data("남의 것".utf8).write(to: here)
        #expect(try edit("덮으면 안 됨", enter) != nil && own.workspace.status.message?.text.contains("파일이 이동했거나") == true)
        #expect(try Data(contentsOf: here) == Data("남의 것".utf8) && edit("", escape) == nil)
        try FileManager.default.removeItem(at: here)
        try FileManager.default.moveItem(at: away, to: here)
        // 대소문자만 바꾸는 것은 같은 파일이다.
        #expect(try edit("Plan", enter) == nil && document.fileURL?.lastPathComponent == "Plan.hwpx")
        #expect(try edit("plan", enter) == nil && document.fileURL?.lastPathComponent == "plan.hwpx")
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).contains("plan.hwpx"))
        // 바깥을 눌러도 바뀐다.
        document.rename(nil)
        shown.titleEditor?.field.stringValue = "3분기"
        shown.makeFirstResponder(own.pageView)
        wait { document.fileURL?.lastPathComponent == "3분기.hwpx" }
        #expect(document.fileURL?.lastPathComponent == "3분기.hwpx" && shown.titleEditor == nil)
    }

    @Test("긴 이름을 고칠 때 칸은 오른쪽의 단추들 앞까지 넓어지고, 그래도 넘치면 글자의 가운데를 자르지 않는다")
    func roomForTitle() throws {
        for (name, isWhole) in [("261228(보도자료) 다가오는 양자시대 질서 있는 양자내성암호 전환을 통해 새로운 체계를", true), (String(repeating: "아주 긴 이름의 문서 ", count: 6), false)] {
            let (document, own, _) = try open("\(name).hwpx")
            defer { document.close() }
            let shown = try #require(own.window as? DocumentWindow)
            shown.setFrame(NSRect(x: -4000, y: 0, width: 1240, height: 800), display: false)
            shown.orderBack(nil)
            defer { shown.orderOut(nil) }
            wait { TitleEditor.title(of: shown) != nil }
            document.rename(nil)
            let field = try #require(shown.titleEditor?.field)
            let font = try #require(field.font)
            // 화면이 작은 기계에서는 macOS가 창을 줄인다. 그때는 자리가 없는 것이 맞다.
            if shown.frame.width >= 1240 { #expect(((field.stringValue as NSString).size(withAttributes: [.font: font]).width <= field.frame.width) == isWhole, "\(field.frame.width)") }
            // 오른쪽 끝에 그려진 글자가 없다. 있으면 다음 글자의 조각이다. 고른 색의 위아래 끝이 섞이지 않게 글자의 가운데만 본다.
            let holder = try #require(field.superview)
            let image = try #require(holder.bitmapImageRepForCachingDisplay(in: field.frame))
            holder.cacheDisplay(in: field.frame, to: image)
            let edge = (image.pixelsHigh / 3..<image.pixelsHigh * 2 / 3).compactMap { image.colorAt(x: image.pixelsWide - 1, y: $0)?.usingColorSpace(.sRGB)?.brightnessComponent }
            #expect(edge.count > 4 && edge.max()! - edge.min()! < 0.05, "\(edge)")
            let search = try #require(shown.toolbar?.visibleItems?.first { $0.itemIdentifier.rawValue == "search" }?.view)
            #expect(field.convert(field.bounds, to: nil).maxX + 40 < search.convert(search.bounds, to: nil).minX)
        }
    }

    @Test("상태줄은 마지막으로 저장한 때를 말하고, 시간이 가면 따라간다")
    func lastSaved() throws {
        let now = Date(timeIntervalSince1970: 1_798_260_000)
        for (ago, words) in [(5.0, "방금 저장"), (59, "방금 저장"), (60, "1분 전 저장"), (12 * 60 + 30, "12분 전 저장"), (3 * 3600, "3시간 전 저장")] { #expect(SavedWords.tell(now.addingTimeInterval(-ago), isEdited: false, now: now) == words) }
        #expect(SavedWords.tell(now, isEdited: true, now: now) == "방금 저장 · 고친 내용 있음" && SavedWords.tell(nil, isEdited: true) == nil)
        #expect(SavedWords.tell(now.addingTimeInterval(-3 * 86400), isEdited: false, now: now)?.hasSuffix("일 저장") == true)
        let (document, own, url) = try open()
        defer { document.close() }
        let status = own.workspace.status
        type("글", own)
        document.save(nil)
        #expect(status.text(.saved) == "방금 저장")
        type("글", own)
        own.refreshNow()
        #expect(status.text(.saved) == "방금 저장 · 고친 내용 있음")
        // 밖에서 바뀌어 저장하지 못했으면 그 시각은 내가 저장한 때가 아니다.
        let before = document.savedAt
        let asking = HancomDocument.askElsewhere
        defer { HancomDocument.askElsewhere = asking }
        HancomDocument.askElsewhere = { _, _ in false }
        try Data(contentsOf: fixture("equation.hwpx")).write(to: url)
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSinceNow: 900)], ofItemAtPath: url.path)
        document.save(nil)
        #expect(document.isDocumentEdited && document.savedAt == before)
        #expect(Bench(try EngineSession(newDocument: "hwpx")).window.workspace.status.text(.saved).isEmpty, "저장한 적 없으면 말하지 않는다")
    }

    @Test("닫은 창은 사라진다. 상태줄의 시계가 붙들지 않는다")
    func closing() throws {
        weak var left: DocumentWindowController?
        weak var bar: StatusBarView?
        try autoreleasepool {
            let (document, own, _) = try open()
            (left, bar) = (own, own.workspace.status)
            // 쓰던 창이어도 같다: 글을 치고, 명령을 찾고, 구성을 바꾸고, 저장했다.
            type("글", own)
            own.perform("view.palette")
            own.perform("view.palette")
            own.act(.setLayout(.compact))
            own.act(.setLayout(.ribbon))
            document.save(nil)
            document.close()
        }
        wait { left == nil && bar == nil }
        #expect(left == nil && bar == nil)
    }

    @Test("공유는 고친 것을 저장한 파일을 넘기고, 저장하지 못하면 넘기지 않는다")
    func sharing() throws {
        let present = DocumentWindowController.present
        defer { DocumentWindowController.present = present }
        var given: [(file: URL, text: String)] = []
        DocumentWindowController.present = { url, _, _ in given.append((url, (try? self.text(url)) ?? "")) }
        let (document, own, url) = try open()
        defer { document.close() }
        own.perform("file.share")
        #expect(given.count == 1 && given[0].file == url, "고친 것이 없으면 바로 넘긴다")
        type("방금 고친 글", own)
        own.perform("file.share")
        wait { given.count == 2 }
        #expect(given.count == 2 && given[1].text.contains("방금 고친 글") && !document.isDocumentEdited)
        // 다른 프로그램이 바꿔 저장이 막혔다.
        type("또 고친 글", own)
        try Data(contentsOf: fixture("equation.hwpx")).write(to: url)
        let asking = HancomDocument.askElsewhere
        defer { HancomDocument.askElsewhere = asking }
        var asked = 0
        HancomDocument.askElsewhere = { _, _ in asked += 1; return false }
        own.perform("file.share")
        wait { asked > 0 }
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
        #expect(asked == 1 && given.count == 2)
    }

    @Test("네 기능은 쓸 수 있을 때만 켜지고 까닭을 말한다")
    func availability() throws {
        let new = Bench(try EngineSession(newDocument: "hwpx"))
        for id in ["file.rename", "file.move", "file.revert"] as [CommandID] { #expect(CommandTable[id].unavailable(in: new.window.stateNow) == "아직 저장한 적이 없는 문서입니다") }
        #expect(CommandTable["file.duplicate"].unavailable(in: new.window.stateNow) == nil)
        let (document, own, _) = try open()
        defer { document.close() }
        #expect(CommandTable["file.rename"].unavailable(in: own.stateNow) == nil)
        // AppKit도 자동 저장을 끈 문서에서 이 메뉴들을 켜 준다.
        for selector in [#selector(NSDocument.duplicate(_:)), #selector(NSDocument.rename(_:)), #selector(NSDocument.move(_:))] { #expect(document.validateUserInterfaceItem(NSMenuItem(title: "", action: selector, keyEquivalent: "")), "\(selector)") }
        #expect(CommandTable["file.revert"].unavailable(in: own.stateNow) == "저장한 뒤로 고친 것이 없습니다")
        type("글", own)
        #expect(CommandTable["file.revert"].unavailable(in: own.stateNow) == nil)
    }

    @Test("복귀하면 저장한 내용의 창이 되고, 고친 것이 없는 문서가 된다")
    func reverting() throws {
        let (document, own, url) = try open()
        defer { document.close() }
        type("버릴 글", own)
        try document.revert(toContentsOf: url, ofType: DocumentController.type)
        document.updateChangeCount(.changeCleared)
        let now = try window(document)
        #expect(now !== own && !now.session.paragraphs.contains { $0.text.contains("버릴 글") } && now.session.state?.modified == false)
    }

    @Test("모양 창이 떠 있으면 복귀하지 않고, 복귀하면 옛 창의 대화상자도 닫힌다. 복귀한 창에서도 하던 내보내기를 안다")
    func revertingWithPanels() throws {
        let (document, own, url) = try open()
        defer { document.close() }
        type("고친 글", own)
        own.present(.charShape)
        document.revertToSaved(nil)
        #expect(own.trying != nil && document.windowControllers.first === own)
        let job = ExportJob()
        own.exporting = job
        let panel = own.dialog
        try document.revert(toContentsOf: url, ofType: DocumentController.type)
        let now = try window(document)
        #expect(own.dialog == nil && panel?.view.window?.isVisible != true && now !== own && now.exporting === job)
        document.exporting = nil
    }

    @Test("내보내는 중에 창을 닫아도, 실패하면 창으로 알린다")
    func exportFailsAfterClosing() throws {
        let (document, own, url) = try open()
        let warn = HancomDocument.warn
        defer { HancomDocument.warn = warn }
        var warned: [String] = []
        HancomDocument.warn = { title, _ in warned.append(title) }
        own.export("pdf", to: url.deletingLastPathComponent().appending(path: "없는 폴더/보고서.pdf"))
        document.close()
        wait { ExportJob.running == 0 && !warned.isEmpty }
        #expect(warned == ["“보고서.pdf”로 내보낼 수 없습니다"])
    }

    @Test("한 창을 좁혀 공유 단추를 빼도 다른 창에는 남는다")
    func toolbarsAreApart() throws {
        let (one, two) = (try Bench.report(), try Bench.report())
        for own in [one, two] { own.resize(CGSize(width: 1240, height: 700)) }
        let has = { (bench: Bench) in bench.window.window?.toolbar?.items.contains { $0.itemIdentifier.rawValue == "file.share" } == true }
        #expect(has(one) && has(two))
        one.resize(CGSize(width: 700, height: 700))
        #expect(!has(one) && has(two))
        // 가장 좁은 창에서도 되돌리기와 다시 실행과 두 판의 단추가 모두 보인다.
        let search = one.window.window?.toolbar?.items.first { $0.itemIdentifier.rawValue == "search" }?.view as? PaletteButton
        #expect(search?.shrinks == true)
    }

    /// 시스템이 창의 상태를 적고 되읽는 길을 그대로 지난다.
    private func remember(_ own: DocumentWindowController) throws -> Data {
        let writer = NSKeyedArchiver(requiringSecureCoding: true)
        own.encodeRestorableState(with: writer)
        writer.finishEncoding()
        return writer.encodedData
    }

    @Test("다시 켜면 쪽과 커서와 확대와 사이드바의 장이 그대로다. 새 창의 설정은 바꾸지 않고, 암호 문서는 적지 않는다")
    func restoring() throws {
        func bench() throws -> Bench {
            let session = try EngineSession(newDocument: "hwpx")
            try session.run([EngineOperation("text.insert", ["at": "s1/p1", "text": .string((1...200).map { "\($0)째 줄의 글" }.joined(separator: "\n"))])])
            try session.select(from: "s1/p1@0", to: "s1/p1@0")
            let own = Bench(session)
            own.resize(CGSize(width: 1100, height: 700))
            return own
        }
        let first = try bench()
        first.page.setZoom(0.9)
        try first.session.select(from: "s1/p150@3", to: "s1/p150@3")
        first.page.refresh()
        first.page.scroll(CGPoint(x: 0, y: first.page.pageFrames[3].minY + 111))
        first.window.workspace.sidebar.select(.pages)
        let data = try remember(first.window)
        let second = try bench()
        let reader = try NSKeyedUnarchiver(forReadingFrom: data)
        second.window.restoreState(with: reader)
        #expect(second.session.place?.caret == "s1/p150@3" && abs(second.page.zoom - 0.9) < 0.001 && second.page.fit == .none)
        #expect(abs(second.page.visibleRect.minY - first.page.visibleRect.minY) < 1 && second.window.workspace.sidebar.pane == .pages)
        #expect(second.window.preferences.view == ViewOptions())
        try first.session.setPassword(UUID().uuidString)
        #expect(try !NSKeyedUnarchiver(forReadingFrom: remember(first.window)).containsValue(forKey: "doocom.caret"))
    }

    @Test("새 창은 마지막 창의 크기를 따르고 화면보다 크지 않다")
    func windowSize() throws {
        let preferences = Preferences(store: nil)
        preferences.windowSize = CGSize(width: 900, height: 640)
        let own = DocumentWindowController(session: try EngineSession(newDocument: "hwpx"), preferences: preferences)
        let room = try #require(own.window?.screen ?? NSScreen.main).visibleFrame.size
        #expect(own.window?.frame.size == CGSize(width: min(900, room.width), height: min(640, room.height)))
        #expect(DocumentWindowController.size(CGSize(width: 9000, height: 9000), on: NSScreen.main) == room)
        #expect(own.window?.tabbingMode == .automatic)
    }
}
