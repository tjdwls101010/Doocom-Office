import AppKit
import DesignSystem
import DoocomKit
import Testing

@testable import DoocomApp

/// 진짜 배포용 문서(글은 "비밀 글"). 엔진이 거절하는 일은 미리 꺼져 있고 까닭이 보인다.
@MainActor
struct ReadOnlyTests {
    private static let reason = "배포용 문서는 읽기만 할 수 있습니다"

    private func open() throws -> Bench {
        let bench = Bench(try EngineSession(opening: fixture("distributed.hwp")))
        bench.resize(CGSize(width: 1240, height: 760))
        return bench
    }

    @Test("제목 아래에 읽기 전용이라고 적고, 고칠 수 있는 문서에는 적지 않는다")
    func subtitle() throws {
        #expect(try open().window.window?.subtitle == "배포용 문서(읽기 전용)")
        #expect(try Bench.report().window.window?.subtitle == "")
    }

    @Test("인쇄와 내보내기는 저장할 곳을 고르기 전에 꺼져 있다")
    func exporting() throws {
        let bench = try open()
        for id in ["file.print", "file.pdf", "file.png", "file.text", "file.markdown"] as [CommandID] {
            #expect(CommandTable[id].unavailable(in: bench.window.state) == "배포용 문서는 인쇄하거나 내보낼 수 없습니다", "\(id)")
            #expect(!bench.window.validateMenuItem(MainMenu.item(CommandTable[id], keymap: bench.window.keymap)), "\(id)")
        }
        for id in ["file.save-as", "edit.copy", "edit.select-all", "file.information"] as [CommandID] { #expect(CommandTable[id].unavailable(in: bench.window.state) != "배포용 문서는 인쇄하거나 내보낼 수 없습니다") }
        let report = try Bench.report()
        for id in ["file.print", "file.pdf", "file.png", "file.text", "file.markdown"] as [CommandID] { #expect(CommandTable[id].unavailable(in: report.window.state) == nil) }
    }

    @Test("다른 이름으로 저장할 때 형식을 바꾸지 못한다")
    func format() throws {
        let locked = HancomDocument()
        try locked.read(from: fixture("distributed.hwp"), ofType: DocumentController.type)
        let picker = try #require(locked.formatPicker { _ in }.descendant(ChoiceField.self))
        #expect(!picker.isEnabled && picker.value == "hwp")
        let free = HancomDocument()
        try free.read(from: fixture("typing.hwpx"), ofType: DocumentController.type)
        #expect(try #require(free.formatPicker { _ in }.descendant(ChoiceField.self)).isEnabled)
    }

    @Test("맞춤법 추천어는 꺼져 있고 까닭을 말하며, 낱말 배우기는 된다")
    func spelling() throws {
        for (bench, isLocked) in [(try open(), true), (Bench(try EngineSession(opening: fixture("typing.hwpx"))), false)] {
            bench.resize(CGSize(width: 1240, height: 760))
            bench.page.spelling.checker = OneWord(word: isLocked ? "비밀" : "글자")
            bench.page.spelling.check(in: bench.page)
            let mistake = try #require(bench.page.spelling.mistakes.first)
            let area = bench.page.viewRect(try #require(mistake.areas.first))
            let menu = ContextMenu.make(for: bench.window, at: CGPoint(x: area.midX, y: area.midY))
            let guess = try #require(menu.items.first { $0.title == "추천" })
            // 메뉴가 펼쳐질 때처럼 켜고 끄는 것을 다시 정한다.
            menu.update()
            #expect(guess.isEnabled == !isLocked && guess.toolTip == (isLocked ? Self.reason : nil))
            #expect(menu.items.first { $0.title.hasSuffix("배우기") }?.isEnabled == true)
        }
    }

    @Test("문서 정보는 볼 수만 있다")
    func information() throws {
        let bench = try open()
        bench.window.present(.information)
        let dialog = try #require(bench.window.dialog)
        dialog.view.select(1)
        let boxes = dialog.view.form.descendants(TextBox.self)
        #expect(boxes.count == 6 && boxes.allSatisfy { !$0.isEnabled })
        #expect(dialog.view.form.descendants(NSTextField.self).contains { $0.stringValue == Self.reason })
        dialog.confirm()
        #expect(bench.window.dialog == nil)
        // 찾아가기의 칸은 문서를 고치지 않으므로 켜져 있다.
        bench.window.present(.goTo)
        #expect(try #require(bench.window.dialog).view.form.descendants(NumberField.self).allSatisfy(\.isEnabled))
        bench.window.dialog?.close()
        let report = try Bench.report()
        report.window.present(.information)
        report.window.dialog?.view.select(1)
        #expect(try #require(report.window.dialog).view.form.descendants(TextBox.self).allSatisfy(\.isEnabled))
    }

    @Test("스타일 칸은 VoiceOver로 눌러도 입히지 않고, 꺼진 것으로 읽힌다")
    func styles() throws {
        // 배포용 견본에는 스타일이 없어, 보고서의 상태를 고칠 수 없는 것으로 바꾼 대역을 쓴다.
        let host = LockedHost(try Bench.report().window.state)
        let locked = StyleGallery(count: 2, controls: ControlSet(host: host), host: host)
        let elements = (locked.accessibilityChildren() ?? []).compactMap { $0 as? NSAccessibilityElement }
        #expect(!elements.isEmpty)
        for element in elements {
            #expect(!element.isAccessibilityEnabled() && element.accessibilityHelp() == Self.reason)
            #expect(!element.accessibilityPerformPress())
        }
        #expect(host.asked == 0, "엔진에 시키고 거절당한 것이 아니다")
        let report = try Bench.report()
        let free = StyleGallery(count: 4, controls: ControlSet(host: report.window), host: report.window)
        let second = try #require((free.accessibilityChildren() ?? [])[1] as? NSAccessibilityElement)
        #expect(second.isAccessibilityEnabled() && second.accessibilityPerformPress())
        #expect(report.session.formats?.style == second.accessibilityLabel())
    }

    @Test("눈금자의 손잡이는 잡히지 않고 까닭을 말한다")
    func ruler() throws {
        for (bench, isLocked) in [(try open(), true), (try Bench.report(), false)] {
            bench.resize(CGSize(width: 1240, height: 760))
            let ruler = bench.window.workspace.ruler
            var asked = 0
            ruler.onChange = { _ in asked += 1 }
            ruler.follow(pageLeft: 100, zoom: 1)
            let left = 100 + CGFloat(try #require(bench.window.state.paper).left)
            #expect((ruler.handle(at: CGPoint(x: left, y: 10)) == nil) == isLocked)
            func event(_ type: NSEvent.EventType, _ x: CGFloat) throws -> NSEvent {
                try #require(NSEvent.mouseEvent(with: type, location: ruler.convert(CGPoint(x: x, y: 10), to: nil), modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            }
            ruler.mouseDown(with: try event(.leftMouseDown, left))
            ruler.mouseDragged(with: try event(.leftMouseDragged, left + 40))
            ruler.mouseUp(with: try event(.leftMouseUp, left + 40))
            #expect(asked == (isLocked ? 0 : 1))
            #expect(ruler.toolTip?.contains("탭이 추가되고") == !isLocked && (!isLocked || ruler.toolTip == Self.reason))
        }
    }
}

@MainActor
private final class LockedHost: CommandHost {
    let state: DocumentState
    let keymap = Keymap()
    let fonts = FontCatalog()
    private(set) var asked = 0
    init(_ state: DocumentState) { self.state = { var own = state; own.engine.editable = false; return own }() }
    func perform(_ id: CommandID) { asked += 1 }
    func run(_ call: EngineCall) { asked += 1 }
}

/// 한 낱말만 틀렸다고 하는 대역. 맞춤법 서비스는 시험마다 답이 다를 수 있다.
@MainActor
private struct OneWord: SpellChecking {
    let word: String
    func mistakes(in text: String) -> [NSRange] { let own = (text as NSString).range(of: word); return own.length > 0 ? [own] : [] }
    func guesses(for word: String) -> [String] { ["추천"] }
    func learn(_ word: String) {}
    func ignore(_ word: String) {}
}
