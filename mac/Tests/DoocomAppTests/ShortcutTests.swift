import AppKit
import Testing

@testable import DoocomApp

/// 단축키는 글자가 아니라 키의 자리로 판정한다. 키 번호는 Apple의 `HIToolbox/Events.h`에 적힌 값이다.
@MainActor
struct ShortcutTests {
    private func key(_ code: UInt16, _ typed: String, _ modifiers: NSEvent.ModifierFlags = []) -> NSEvent {
        NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: 0, context: nil,
            characters: typed, charactersIgnoringModifiers: typed, isARepeat: false, keyCode: code
        )!
    }

    private func command(_ recognizer: inout ShortcutRecognizer, _ event: NSEvent, cells: Bool = false) -> ShortcutRecognizer.Answer {
        recognizer.feed(event, inCellBlock: cells)
    }

    @Test("한글 입력 상태에서도 같은 키면 같은 기능이다")
    func hangulLayout() {
        var recognizer = ShortcutRecognizer(keymap: Keymap())
        // ⌥L: L 자리에는 두벌식의 ㅣ가 있다.
        #expect(command(&recognizer, key(0x25, "ㅣ", .option)) == .command("char.shape"))
        #expect(command(&recognizer, key(0x25, "l", .option)) == .command("char.shape"))
        #expect(command(&recognizer, key(0x11, "ㅅ", .option)) == .command("para.shape"))
        #expect(command(&recognizer, key(0x2D, "ㅜ", [.option, .shift])) == .command("char.spacing.narrower"))
        #expect(command(&recognizer, key(0x0D, "ㅉ", [.option, .shift])) == .command("char.spacing.wider"))
    }

    @Test("두 단계 단축키는 첫 키를 기다렸다가 둘째 키에서 실행한다")
    func chords() {
        var recognizer = ShortcutRecognizer(keymap: Keymap())
        #expect(command(&recognizer, key(0x2D, "ㅜ", .control)) == .waiting("⌃N"))
        #expect(command(&recognizer, key(0x11, "ㅅ")) == .command("table.create"))
        // 둘째 키를 ⌃를 누른 채 쳐도 된다. 한컴에서 손을 떼지 않고 치는 사람이 많다.
        _ = command(&recognizer, key(0x2D, "n", .control))
        #expect(command(&recognizer, key(0x11, "t", .control)) == .command("table.create"))
        _ = command(&recognizer, key(0x2D, "n", .control))
        #expect(command(&recognizer, key(0x35, "\u{1b}")) == .cancelled)
        _ = command(&recognizer, key(0x2D, "n", .control))
        #expect(command(&recognizer, key(0x07, "x")) == .unknown("⌃N X"), "모르는 둘째 키가 본문에 찍히면 안 된다")
        #expect(command(&recognizer, key(0x11, "t")) == .pass)
    }

    @Test("셀 블록에서만 S·M·W·H가 기능이 된다")
    func cellBlock() {
        var recognizer = ShortcutRecognizer(keymap: Keymap())
        #expect(command(&recognizer, key(0x01, "ㄴ")) == .pass)
        #expect(command(&recognizer, key(0x01, "ㄴ"), cells: true) == .command("cell.split"))
        #expect(command(&recognizer, key(0x2E, "ㅡ"), cells: true) == .command("cell.merge"))
        #expect(command(&recognizer, key(0x0D, "ㅈ"), cells: true) == .command("table.equalize.widths"))
        #expect(command(&recognizer, key(0x04, "ㅗ"), cells: true) == .command("table.equalize.heights"))
    }

    @Test("기능 키", arguments: [(UInt16(0x60), "table.block"), (0x61, "style.dialog"), (0x62, "page.setup"), (0x63, "edit.block")])
    func functionKeys(code: UInt16, id: String) {
        var recognizer = ShortcutRecognizer(keymap: Keymap())
        #expect(command(&recognizer, key(code, "", .function)) == .command(CommandID(id)))
    }

    @Test("한자 변환에 쓰는 ⌥Return과 보통 글자는 지나간다")
    func passing() {
        var recognizer = ShortcutRecognizer(keymap: Keymap())
        #expect(command(&recognizer, key(0x24, "\r", .option)) == .pass)
        #expect(command(&recognizer, key(0x00, "ㅁ")) == .pass)
        #expect(command(&recognizer, key(0x00, "ㅁ", .shift)) == .pass)
    }

    @Test("Mac과 한컴이 같은 키를 쓰면 Mac이 이기고, 진 쪽을 알려 준다")
    func macWins() {
        let commands = [
            Command.sample("hancom", keys: [.hancom("⌘P")]),
            Command.sample("mac", keys: [.mac("⌘P")]),
            Command.sample("prefix", keys: [.hancom("⌘P T")]),
        ]
        let keymap = Keymap(commands: commands)
        #expect(keymap.command(for: "⌘P") == "mac")
        #expect(keymap.losers.map(\.command) == ["hancom", "prefix"], "먼저 끝나는 단축키가 있으면 두 단계의 첫 키로 쓸 수 없다")
    }

    @Test("설정에서 바꾼 단축키는 무엇보다 앞선다")
    func overriding() {
        let keymap = Keymap(overrides: ["char.shape": ["⌘P"], "file.print": []])
        #expect(keymap.command(for: "⌘P") == "char.shape")
        #expect(keymap.command(for: "⌥L") == nil)
        #expect(keymap.shortcuts(of: "file.print").isEmpty)
    }

    @Test("기본 단축키끼리는 겹치지 않는다")
    func noDefaultConflicts() { #expect(Keymap().losers.isEmpty, "\(Keymap().losers)") }

    @Test("단축키를 글로 적고 다시 읽는다", arguments: ["⌥L", "⌃N T", "⌥⇧N", "⌘⌥R", "F5", "⌘]", "⌃↩", "⇧⌘S"])
    func text(own: String) throws {
        let parsed = try #require(Shortcut(own))
        #expect(Shortcut(parsed.text) == parsed)
    }
}
