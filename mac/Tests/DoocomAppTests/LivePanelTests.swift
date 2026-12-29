import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 본문 옆에 떠서 고르는 값을 바로 보이는 모양 창
@MainActor
struct LivePanelTests {
    private let anywhere = NSRange(location: NSNotFound, length: 0)

    private func open(_ id: DialogID, in bench: Bench) throws -> (DialogController, Hand) {
        bench.window.present(id)
        let dialog = try #require(bench.window.dialog)
        #expect(dialog.isLive)
        return (dialog, Hand(view: dialog.view))
    }

    /// 다음 차례에 하기로 한 일(입혀 보기)을 하게 한다.
    private func settle(_ seconds: Double = 0.05) { RunLoop.main.run(until: Date(timeIntervalSinceNow: seconds)) }

    private func size(_ bench: Bench) -> JSONValue? { bench.value("char.format", "set.size") }

    @Test("고르는 대로 문서에 보이고, 설정하면 되돌리기 한 번이다")
    func showsAtOnce() throws {
        let bench = try Bench.report()
        let recorded = bench.session.recorded
        let (dialog, hand) = try open(.charShape, in: bench)
        for value in ["20", "30"] {
            try hand.set("크기", value)
            settle()
            #expect(size(bench) == .string("\(value)pt"))
        }
        try hand.set("진하게")
        settle()
        #expect(bench.session.recorded == recorded && bench.session.state?.modified == true)
        dialog.confirm()
        #expect(bench.window.dialog == nil && size(bench) == "30pt" && bench.value("char.format", "set.bold") == true)
        #expect(bench.session.state?.undoName == "글자 모양" && bench.session.undo() && size(bench) == "10pt")
    }

    @Test("취소하거나 ⌘Z를 누르면 열기 전으로 돌아가고 다시 실행할 것이 남는다", arguments: [true, false])
    func cancels(byUndo: Bool) throws {
        let bench = try Bench.report()
        bench.window.perform("char.bold")
        #expect(bench.session.undo())
        bench.page.refresh(contentChanged: true)
        try bench.pick(.text(Report.body, 0, 5))
        let before = try bench.snapshot()
        let (dialog, hand) = try open(.paraShape, in: bench)
        try hand.set("왼쪽", "50")
        settle()
        #expect(bench.value("para.format", "set.margin_left") == "50pt")
        if byUndo { bench.page.undo(nil) } else { dialog.view.cancel.press() }
        #expect(bench.window.dialog == nil && !bench.window.state.isTrying)
        #expect(Bench.changes(before, try bench.snapshot()).isEmpty)
        #expect(bench.session.state?.redoName == "진하게")
    }

    @Test("고른 것이 없는 값으로 돌려놓으면 처음 모습이 보인다")
    func backToGiven() throws {
        let bench = try Bench.report()
        let (dialog, hand) = try open(.charShape, in: bench)
        try hand.set("크기", "30")
        settle()
        try hand.set("크기", "10")
        settle()
        #expect(size(bench) == "10pt")
        let recorded = bench.session.recorded
        dialog.confirm()
        #expect(bench.session.recorded == recorded)
    }

    @Test("치던 수는 잠깐 쉬면 칸을 떠나지 않아도 보이고, 칸의 글은 친 그대로다")
    func pausedTyping() throws {
        let bench = try Bench.report()
        let (dialog, _) = try open(.charShape, in: bench)
        let field = try #require(dialog.view.form.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "크기" })
        dialog.view.layoutSubtreeIfNeeded()
        // 진짜로 치듯 칸의 편집기에 넣는다. `stringValue`를 바꾸면 치기를 끝낸 것이 된다.
        #expect(dialog.view.window?.makeFirstResponder(field.input) == true)
        let editor = try #require(field.input.currentEditor() as? NSTextView)
        func type(_ text: String) { editor.insertText(text, replacementRange: NSRange(location: 0, length: (editor.string as NSString).length)) }
        type("24")
        settle(0.2)
        #expect(size(bench) == "10pt", "아직 치는 중이다")
        settle(0.5)
        #expect(size(bench) == "24pt" && editor.string == "24")
        // 넘친 수는 아직 치는 중으로 본다.
        type("99999")
        settle(0.6)
        #expect(size(bench) == "24pt" && dialog.view.model.problem == nil)
        dialog.confirm()
        #expect(bench.window.dialog != nil && dialog.view.model.problem?.contains("크기") == true)
        dialog.close()
    }

    @Test("보낸 수를 처음의 글로 되돌려 치면 문서도 처음 값이다", arguments: [true, false])
    func typingBack(pauses: Bool) throws {
        let bench = try Bench.report()
        let (dialog, _) = try open(.charShape, in: bench)
        let field = try #require(dialog.view.form.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "크기" })
        dialog.view.layoutSubtreeIfNeeded()
        #expect(dialog.view.window?.makeFirstResponder(field.input) == true)
        let editor = try #require(field.input.currentEditor() as? NSTextView)
        for text in ["24", "10 pt"] {
            editor.insertText(text, replacementRange: NSRange(location: 0, length: (editor.string as NSString).length))
            if text == "24" || pauses { settle(0.6) }
        }
        let recorded = bench.session.recorded
        dialog.confirm()
        #expect(size(bench) == "10pt" && bench.session.recorded == recorded)
    }

    @Test("닫은 창에서 늦게 온 수가 다음에 연 창의 문서에 들어가지 않는다")
    func lateNumber() throws {
        let bench = try Bench.report()
        let (dialog, _) = try open(.charShape, in: bench)
        let field = try #require(dialog.view.form.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "크기" })
        dialog.view.layoutSubtreeIfNeeded()
        #expect(dialog.view.window?.makeFirstResponder(field.input) == true)
        let editor = try #require(field.input.currentEditor() as? NSTextView)
        editor.insertText("36", replacementRange: NSRange(location: 0, length: (editor.string as NSString).length))
        dialog.close()
        let (next, _) = try open(.paraShape, in: bench)
        settle(0.7)
        #expect(size(bench) == "10pt")
        next.close()
        withExtendedLifetime(dialog) {}
    }

    @Test("창이 키 창일 때 메뉴의 되돌리기는 창을 그만두고, 닫기는 묻는다")
    func menuFromPanel() throws {
        let (document, bench, _) = try document()
        let (dialog, _) = try open(.charShape, in: bench)
        let panel = try #require(dialog.view.window as? LivePanel)
        let item = { (id: CommandID) in MainMenu.item(CommandTable[id], keymap: bench.window.keymap) }
        // 고친 적이 없는 문서다. 되돌릴 것이 없어도 창은 그만둘 수 있어야 한다.
        #expect(bench.session.state?.canUndo == false && panel.validateMenuItem(item("edit.undo")) && panel.validateMenuItem(item("file.close")))
        #expect(CommandTable["edit.undo"].name(in: bench.window.stateNow) == "되돌리기: 글자 모양")
        #expect(!panel.validateMenuItem(item("edit.redo")))
        panel.undo(nil)
        #expect(bench.window.dialog == nil)
        document.close()
    }

    @Test("떠 있는 동안에도 리본과 단축키의 저장이 된다")
    func savesByCommand() throws {
        let (document, bench, _) = try document()
        let (dialog, hand) = try open(.charShape, in: bench)
        try hand.set("크기", "33")
        settle()
        bench.window.refreshNow()
        for id in ["file.save", "file.save-as", "file.close", "app.quit", "window.minimize", "edit.copy"] as [CommandID] { #expect(CommandTable[id].unavailable(in: bench.window.state) == nil, "\(id.name)") }
        for id in ["edit.cut", "edit.paste", "edit.redo", "edit.select-all"] as [CommandID] { #expect(CommandTable[id].unavailable(in: bench.window.state) == Need.trying, "\(id.name)") }
        #expect(CommandTable["file.save"].whileTrying == .settles)
        #expect(bench.window.settleTrial() && bench.window.dialog == nil && size(bench) == "33pt")
        withExtendedLifetime(dialog) {}
        document.close()
    }

    @Test("떠 있는 동안 본문을 끌거나 화면 낭독기가 골라도 고른 곳이 그대로고, 그만두면 고친 문서가 아니다")
    func holdsSelection() throws {
        let (document, bench, _) = try document()
        let place = bench.session.place
        let (dialog, hand) = try open(.charShape, in: bench)
        func mouse(_ type: NSEvent.EventType, _ x: CGFloat) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(with: type, location: bench.page.convert(CGPoint(x: x, y: 300), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        }
        bench.page.mouseDown(with: try mouse(.leftMouseDown, 300))
        bench.page.mouseDragged(with: try mouse(.leftMouseDragged, 420))
        bench.page.mouseUp(with: try mouse(.leftMouseUp, 420))
        bench.page.setAccessibilitySelectedTextRange(NSRange(location: 0, length: 2))
        #expect(bench.session.place == place && bench.window.dialog === dialog)
        try hand.set("크기", "33")
        settle()
        dialog.close()
        #expect(!document.isDocumentEdited && size(bench) != "33pt")
        document.close()
    }

    @Test("떠 있는 동안 본문에 치거나 누르거나 다른 기능을 불러도 문서가 그대로다")
    func holdsEditing() throws {
        let bench = try Bench.report()
        let texts = bench.session.paragraphs.map(\.text)
        let (dialog, hand) = try open(.charShape, in: bench)
        try hand.set("크기", "30")
        settle()
        let place = bench.session.place
        bench.page.insertText("가", replacementRange: anywhere)
        bench.page.setMarkedText("ㄱ", selectedRange: NSRange(location: 1, length: 0), replacementRange: anywhere)
        bench.page.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        for id in ["insert.footnote", "para.shape", "edit.find", "page.break.page", "edit.format.copy"] as [CommandID] { bench.window.perform(id) }
        bench.window.go(to: "s1/p5@0", "s1/p5@3")
        #expect(bench.session.paragraphs.map(\.text) == texts && bench.window.dialog === dialog && !bench.page.hasMarkedText())
        #expect(bench.session.place == place && size(bench) == "30pt")
        // 보기만 바꾸는 것은 된다.
        let zoom = bench.page.zoom
        bench.window.perform("view.zoom.in")
        #expect(bench.page.zoom > zoom)
        // 도구들은 꺼지고 까닭을 말한다.
        #expect(CommandTable["char.bold"].unavailable(in: bench.window.state) == Need.trying)
        #expect(CommandTable["edit.undo"].unavailable(in: bench.window.state) == nil)
        dialog.close()
        #expect(CommandTable["char.bold"].unavailable(in: bench.window.state) == nil)
    }

    @Test("고른 글이 없으면 그렇다고 말하고, 취소하면 이어 칠 모양도 그대로다")
    func typingShape() throws {
        let bench = try Bench.report(.caret("s1/p3@3"))
        let (dialog, hand) = try open(.charShape, in: bench)
        #expect(dialog.view.descendants(NSTextField.self).contains { $0.stringValue.contains("선택한 글이 없어") })
        try hand.set("크기", "30")
        settle()
        #expect(size(bench) == "30pt")
        dialog.close()
        #expect(size(bench) == "10pt" && bench.session.state?.modified == true)
        let (again, second) = try open(.charShape, in: bench)
        try second.set("크기", "30")
        again.confirm()
        bench.page.insertText("새", replacementRange: anywhere)
        try bench.pick(.text("s1/p3", 3, 4))
        #expect(size(bench) == "30pt")
    }

    @Test("편집 용지도 고르는 대로 보이고, 새 구역으로 나누는 것까지 취소된다")
    func pageSetup() throws {
        let bench = try Bench.report(.caret("s1/p5@0"))
        let (dialog, hand) = try open(.pageSetup, in: bench)
        let width = bench.session.pageSize(0).width
        try hand.set("용지 방향/가로")
        settle()
        #expect(bench.session.pageSize(0).width > width && bench.page.pageFrames[0].width > bench.page.pageFrames[0].height)
        try hand.set("범위", "여기부터 새 구역으로")
        settle()
        #expect(bench.session.pageSize(0).width == width && bench.session.paragraphs.contains { $0.at == "s2/p1" })
        dialog.close()
        #expect(!bench.session.paragraphs.contains { $0.at.hasPrefix("s2/") } && bench.session.place?.to == "s1/p5@0")
    }

    // MARK: 저장과 닫기

    private func document() throws -> (HancomDocument, Bench, URL) {
        let url = try temporaryFolder().appending(path: "보고서.hwpx")
        try FileManager.default.copyItem(at: fixture("typing.hwpx"), to: url)
        let document = try HancomDocument(contentsOf: url, ofType: "한글 문서")
        document.recovery = nil
        document.makeWindowControllers()
        let window = try #require(document.windowControllers.first as? DocumentWindowController)
        try window.session.select(from: "s1/p3@0", to: "s1/p3@3")
        window.refreshNow()
        return (document, Bench(showing: window), url)
    }

    @Test("떠 있는 채 저장하면 보이던 것이 파일에 있고, 되돌릴 수 있다")
    func savesWhatIsShown() throws {
        let (document, bench, url) = try document()
        let (_, hand) = try open(.charShape, in: bench)
        try hand.set("크기", "33")
        settle()
        document.save(nil)
        settle(0.2)
        #expect(bench.window.dialog == nil && !document.isDocumentEdited)
        let saved = try EngineSession(opening: url)
        try saved.select(from: "s1/p3@0", to: "s1/p3@3")
        #expect(try saved.properties(of: "char.format")["set.size"] == "33pt")
        #expect(bench.session.state?.undoName == "글자 모양")
        document.close()
    }

    @Test("암호가 걸렸는지와 저장하면 어떻게 되는지가 창 제목 아래와 암호 창에 늘 보인다")
    func lockIsShown() throws {
        let (document, bench, _) = try document()
        let window = try #require(bench.window.window)
        func told() throws -> [String] {
            bench.page.refresh(contentChanged: true)
            bench.window.refreshNow()
            bench.window.present(.password)
            let dialog = try #require(bench.window.dialog)
            defer { dialog.close() }
            return [window.subtitle, try #require(dialog.view.descendants(NSTextField.self).map(\.stringValue).first { $0.contains("암호") && $0 != "문서 암호" && !$0.contains("새") })]
        }
        #expect(try told() == ["", "암호 없음"])
        try bench.session.setPassword(UUID().uuidString)
        #expect(try told() == ["저장하면 암호가 걸림", "저장하면 암호가 걸림"])
        // 다른 일을 해도 남는다.
        bench.window.say("다른 말")
        #expect(window.subtitle == "저장하면 암호가 걸림")
        document.save(nil)
        settle(0.2)
        #expect(window.subtitle == "암호 문서", "저장이 끝나면 다음 일을 기다리지 않는다")
        #expect(try told() == ["암호 문서", "암호가 걸려 있음"])
        try bench.session.setPassword(nil)
        #expect(try told() == ["저장하면 암호가 풀림", "저장하면 암호가 풀림"])
        document.close()
    }

    @Test("도구의 칸에 읽을 수 없는 수를 쳐 두었으면 저장하지 않고 까닭을 말하며, 다시 저장하면 저장된다")
    func refusesUnreadableNumber() throws {
        let (document, bench, url) = try document()
        try bench.session.run([EngineOperation("text.insert", ["at": "s1/p1@0", "text": "고침"])])
        let before = try Data(contentsOf: url)
        bench.window.setOptions(ViewOptions(inspector: true))
        bench.window.refreshNow()
        let field = try #require(bench.window.workspace.inspector.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "글자 크기" })
        bench.window.window?.makeFirstResponder(field.input)
        field.input.stringValue = "가나"
        document.save(nil)
        settle(0.2)
        #expect(try Data(contentsOf: url) == before)
        #expect(bench.window.workspace.status.message?.text.contains("숫자가 아니어서") == true, "\(bench.window.workspace.status.message?.text ?? "")")
        document.save(nil)
        settle(0.2)
        #expect(try Data(contentsOf: url) != before)
        document.close()
    }

    @Test("받을 수 없는 값이 있으면 저장하지 않고 창에 까닭을 보인다")
    func refusesToSave() throws {
        let (document, bench, url) = try document()
        let before = try Data(contentsOf: url)
        let (dialog, _) = try open(.charShape, in: bench)
        let field = try #require(dialog.view.form.descendants(NumberField.self).first { $0.input.accessibilityLabel() == "크기" })
        dialog.view.window?.makeFirstResponder(field.input)
        field.input.stringValue = "99999"
        document.save(nil)
        settle(0.2)
        #expect(bench.window.dialog === dialog && dialog.view.model.problem?.contains("크기") == true)
        #expect(try Data(contentsOf: url) == before)
        dialog.close()
        document.close()
    }

    @Test("고치지 않은 문서라도 떠 있는 창이 있으면 닫지 않고 묻는다")
    func holdsClosing() throws {
        let (document, bench, _) = try document()
        let (dialog, _) = try open(.charShape, in: bench)
        let asker = Asker()
        document.canClose(withDelegate: asker, shouldClose: #selector(Asker.document(_:shouldClose:contextInfo:)), contextInfo: nil)
        #expect(asker.answer == false && dialog.view.model.problem?.contains("닫기 전에") == true && bench.window.dialog === dialog)
        dialog.close()
        document.canClose(withDelegate: asker, shouldClose: #selector(Asker.document(_:shouldClose:contextInfo:)), contextInfo: nil)
        #expect(asker.answer == true)
        document.close()
    }

    private final class Asker: NSObject {
        var answer: Bool?
        @objc func document(_ document: NSDocument, shouldClose: Bool, contextInfo: UnsafeMutableRawPointer?) { answer = shouldClose }
    }

    // MARK: 자리와 모습

    @Test("고른 글을 가리지 않는 곳에 놓고, 옮겨 둔 자리가 가리지 않으면 거기에 놓는다")
    func placing() {
        let (screen, size) = (CGRect(x: 0, y: 0, width: 1500, height: 900), CGSize(width: 500, height: 600))
        let place = { (target: CGRect, remembered: CGPoint?) in CGRect(origin: LivePanel.place(size, beside: target, on: [screen, CGRect(x: 1500, y: 0, width: 1000, height: 700)], remembered: remembered), size: size) }
        // 오른쪽에 자리가 있으면 오른쪽, 없으면 왼쪽이다.
        #expect(place(CGRect(x: 300, y: 500, width: 400, height: 60), nil).minX == 720)
        #expect(place(CGRect(x: 700, y: 500, width: 700, height: 60), nil).maxX == 680)
        // 가로로 꽉 찼으면 아래나 위다.
        let wide = CGRect(x: 100, y: 700, width: 1300, height: 60)
        #expect(place(wide, nil).maxY == 680)
        for target in [wide, CGRect(x: 300, y: 850, width: 400, height: 40), CGRect(x: 0, y: 0, width: 30, height: 20)] {
            #expect(!place(target, nil).intersects(target) && screen.contains(place(target, nil)))
        }
        #expect(place(CGRect(x: 300, y: 500, width: 400, height: 60), CGPoint(x: 900, y: 100)).origin == CGPoint(x: 900, y: 100))
        #expect(place(CGRect(x: 300, y: 500, width: 400, height: 60), CGPoint(x: 350, y: 100)).minX == 720)
        #expect(screen.contains(place(CGRect(x: 100, y: 500, width: 100, height: 60), CGPoint(x: -5000, y: -300))))
        // 다른 화면에 옮겨 두었으면 거기에 둔다.
        #expect(place(CGRect(x: 300, y: 500, width: 400, height: 60), CGPoint(x: 1900, y: 50)).origin == CGPoint(x: 1900, y: 50))
        // 화면보다 크면 제목이 있는 위쪽이 보인다.
        #expect(CGRect(origin: LivePanel.place(size, beside: .zero, on: [CGRect(x: 0, y: 0, width: 1500, height: 500)]), size: size).maxY == 500)
    }

    @Test("고른 줄들은 한 덩어리로 두르고, 먼 것은 따로 두른다")
    func outline() {
        let lines = [CGRect(x: 50, y: 0, width: 100, height: 10), CGRect(x: 0, y: 16, width: 150, height: 10), CGRect(x: 0, y: 32, width: 40, height: 10)]
        let pieces = { (areas: [CGRect]) in
            var count = 0
            PageView.outline(of: areas).applyWithBlock { if $0.pointee.type == .moveToPoint { count += 1 } }
            return count
        }
        #expect(pieces(lines) == 1)
        #expect(pieces(lines + [CGRect(x: 0, y: 400, width: 40, height: 10)]) == 2)
        #expect(pieces([]) == 0)
    }

    @Test("떠 있는 동안의 창")
    func looks() throws {
        for appearance in [NSAppearance.Name.aqua, .darkAqua] {
            let bench = try Bench.shown(size: CGSize(width: 1240, height: 860), appearance: appearance)
            try bench.pick(.text(Report.body, 0, 60))
            let (dialog, hand) = try open(.charShape, in: bench)
            try hand.set("글자 색", "#d02020")
            try hand.set("음영 색", "#fff2a8")
            settle()
            try Screen.shoot(bench.window.workspace, "바로 보기-본문-\(appearance == .aqua ? "light" : "dark")")
            dialog.view.appearance = NSAppearance(named: appearance)
            try Screen.shoot(dialog.view, "바로 보기-창-\(appearance == .aqua ? "light" : "dark")")
            dialog.close()
        }
    }
}
