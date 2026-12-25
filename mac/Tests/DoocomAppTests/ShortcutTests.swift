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

    private func command(_ recognizer: inout ShortcutRecognizer, _ event: NSEvent, _ scopes: [ShortcutScope] = [.anywhere]) -> ShortcutRecognizer.Answer {
        recognizer.feed(event, in: scopes)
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

    /// 설정은 "바꾸면 그쪽은 꺼집니다"라고 말한다. 그쪽도 사용자가 정해 둔 것이면 거기서 빼야 한다.
    @Test("이미 다른 기능에 정해 둔 단축키를 옮기면 새 기능의 것이 된다")
    func reassigning() throws {
        let key = try #require(Shortcut("⌃⌥⌘9"))
        for (first, second) in [("char.bold", "edit.find"), ("edit.find", "char.bold")] as [(CommandID, CommandID)] {
            var own: [CommandID: [String]] = [:]
            Keymap.assign(key, to: first, in: &own)
            #expect(Keymap(overrides: own).command(for: key) == first)
            Keymap.assign(key, to: second, in: &own)
            let map = Keymap(overrides: own)
            #expect(map.command(for: key) == second && map.shortcuts(of: second) == [key], "\(first) → \(second)")
            #expect(!map.shortcuts(of: first).contains(key))
        }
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

    private let cells: [ShortcutScope] = [.cells, .table, .anywhere]

    @Test("셀 블록에서만 S·M·W·H가 기능이 된다")
    func cellBlock() {
        var recognizer = ShortcutRecognizer(keymap: Keymap())
        #expect(command(&recognizer, key(0x01, "ㄴ")) == .pass)
        #expect(command(&recognizer, key(0x01, "ㄴ"), cells) == .command("cell.split"))
        #expect(command(&recognizer, key(0x2E, "ㅡ"), cells) == .command("cell.merge"))
        #expect(command(&recognizer, key(0x0D, "ㅈ"), cells) == .command("table.equalize.widths"))
        #expect(command(&recognizer, key(0x04, "ㅗ"), cells) == .command("table.equalize.heights"))
    }

    @Test("같은 키도 표 안과 셀 블록, 고른 개체에서 저마다의 일을 한다")
    func scopes() {
        var recognizer = ShortcutRecognizer(keymap: Keymap())
        let enter = key(0x24, "\r", .control)
        #expect(command(&recognizer, enter) == .command("page.break.page"))
        #expect(command(&recognizer, enter, [.table, .anywhere]) == .command("table.insert.below"))
        #expect(command(&recognizer, key(0x62, "", .function)) == .command("page.setup"))
        #expect(command(&recognizer, key(0x62, "", .function), cells) == .command("table.block.column"))
        // ⇧Home은 글에서는 줄 처음까지 고르기라 지나간다.
        #expect(command(&recognizer, key(0x73, "", [.shift, .function])) == .pass)
        #expect(command(&recognizer, key(0x73, "", [.shift, .function]), [.object, .anywhere]) == .command("object.over-text"))
    }

    /// 한컴의 공식 단축키 일람에서 v0.1의 기능에 해당하는 것. Ctrl은 ⌃, Alt는 ⌥, Insert는 PC 자판의 Insert다.
    @Test("공식 일람의 단축키가 그 기능을 부른다", arguments: [
        ("⌥N", "file.new"), ("⌃⌥N", "file.start"), ("⌥O", "file.open"), ("⌥S", "file.save"), ("⌃S", "file.save"), ("⌥V", "file.save-as"), ("⌃Q I", "file.information"), ("⌃Q D", "file.information"), ("⌥P", "file.print"),
        ("⌥X", "app.quit"), ("⌃Z", "edit.undo"), ("⌃⇧Z", "edit.redo"), ("⌃X", "edit.cut"), ("⇧⌦", "edit.cut"), ("⌃C", "edit.copy"), ("⇧Insert", "edit.paste"), ("⌃⌥V", "edit.paste.special"), ("⌥C", "edit.format.brush"),
        ("F3", "edit.block"), ("⌃T", "edit.delete.word"), ("⌃⌦", "edit.delete.word"), ("⌃⌫", "edit.delete.word-before"), ("⌃Y", "edit.delete.line"), ("⌥Y", "edit.delete.line-rest"), ("⌃Q F", "edit.find"), ("⌃Q A", "edit.replace"),
        ("⌃L", "edit.find.next"), ("⌃Q L", "edit.find.previous"), ("⌥G", "edit.go-to"), ("⌃G P", "view.zoom.page"), ("⌃G W", "view.zoom.width"), ("⌃G Q", "view.zoom.actual"), ("⇧Num+", "view.zoom.in"), ("⌃G Z", "view.full-screen"),
        ("⌃F10", "insert.character"), ("⌃N N", "insert.footnote"), ("⌃N E", "insert.endnote"), ("⌃N I", "insert.picture"), ("⌃N B", "insert.textbox"), ("⌃N C", "object.caption"), ("⌃N K", "object.properties"), ("⌃K B", "insert.bookmark"),
        ("⌃K H", "insert.hyperlink"), ("⌃K E", "insert.click-here"), ("F1", "help.shortcuts"), ("⌥L", "char.shape"), ("⌥T", "para.shape"), ("⌃K N", "para.numbering"), ("⌃K O", "para.numbering"), ("F6", "style.dialog"),
        ("⌃⇧Insert", "para.list.number"), ("⌥⇧Insert", "para.list.restart"), ("⌃⇧⌦", "para.list.bullet"), ("⌃Insert", "para.list.outline"), ("⌃Num-", "para.level.up"), ("⌃Num+", "para.level.down"), ("⌃1", "style.apply.1"), ("⌃0", "style.apply.10"),
        ("⌥⇧E", "char.larger"), ("⌃]", "char.larger"), ("⌥⇧R", "char.smaller"), ("⌃[", "char.smaller"), ("⌥⇧W", "char.spacing.wider"), ("⌥⇧N", "char.spacing.narrower"), ("⌥⇧J", "char.ratio.narrower"), ("⌥⇧K", "char.ratio.wider"),
        ("⌃U", "char.underline"), ("⌥⇧B", "char.bold"), ("⌃I", "char.italic"), ("⌥⇧P", "char.superscript"), ("⌥⇧S", "char.subscript"), ("⌥⇧C", "char.plain"), ("⌃M R", "char.color.red"), ("⌃M K", "char.color.black"),
        ("⌃⇧E", "para.outdent"), ("⌃⇧G", "para.indent"), ("⌃⇧D", "para.right.wider"), ("⌃⇧F", "para.right.narrower"), ("⌃⇧O", "para.first.outdent"), ("⌃⇧I", "para.first.indent"), ("⌥⇧Z", "para.spacing.wider"), ("⌃⇧W", "para.spacing.wider"),
        ("⌥⇧A", "para.spacing.narrower"), ("⌃⇧Q", "para.spacing.narrower"), ("⌃⇧M", "para.align.justify"), ("⌃⇧L", "para.align.left"), ("⌃⇧R", "para.align.right"), ("⌃⇧C", "para.align.center"), ("⌃⇧T", "para.align.distribute"),
        ("F7", "page.setup"), ("⌃N H", "page.header-footer"), ("⌃N P", "page.number"), ("⌃N S", "page.hide"), ("⌃N G", "page.section"), ("⌃↩", "page.break.page"), ("⌃J", "page.break.page"), ("⌃⇧↩", "page.break.column"), ("⌥⇧↩", "page.break.section"),
        ("F8", "tools.spelling.next"), ("⌃N T", "table.create"), ("F5", "table.block"),
    ])
    func official(keys: String, id: String) { #expect(Keymap().command(for: keys)?.name == id) }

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

    @Test("모든 명령에 맥북의 자판으로 누를 수 있는 단축키가 있거나 처음부터 없다")
    func macBookKeys() {
        let keymap = Keymap()
        // Home, End, Page Up/Down과 앞으로 지우기는 fn과 함께 누를 수 있다. Insert와 숫자판은 없다.
        func isThere(_ own: Shortcut) -> Bool { !own.strokes.contains { [0x72, 0x45, 0x4E].contains($0.code) } }
        let stuck = CommandTable.all.map(\.id).filter { id in !keymap.shortcuts(of: id).isEmpty && !keymap.shortcuts(of: id).contains(where: isThere) }
        #expect(stuck.isEmpty, "\(stuck)")
    }

    @Test("Mac의 단축키로 적은 것은 macOS의 글 편집이 쓰는 키를 뺏지 않는다")
    func keepsTextKeys() throws {
        let file = URL(filePath: "/System/Library/Frameworks/AppKit.framework/Resources/StandardKeyBinding.dict")
        let known = try #require(try PropertyListSerialization.propertyList(from: Data(contentsOf: file), format: nil) as? [String: Any]).filter { ($0.value as? String) != "noop:" }
        let arrows: [String: Int] = ["←": NSLeftArrowFunctionKey, "→": NSRightArrowFunctionKey, "↑": NSUpArrowFunctionKey, "↓": NSDownArrowFunctionKey]
        func binding(_ own: KeyStroke) -> String {
            let name = KeyStroke(code: own.code).text
            let key = arrows[name].map { String(Character(Unicode.Scalar($0)!)) } ?? (name == "↩" ? "\r" : name.lowercased())
            return [(KeyStroke.Modifiers.control, "^"), (.option, "~"), (.shift, "$"), (.command, "@")].filter { own.modifiers.contains($0.0) }.map(\.1).joined() + key
        }
        func norm(_ own: String) -> String { String(own.prefix { "^~$@".contains($0) }.sorted()) + own.drop { "^~$@".contains($0) } }
        let taken = Set(known.keys.map(norm))
        #expect(taken.contains(norm("~\(Character(Unicode.Scalar(NSRightArrowFunctionKey)!))")), "이 시험이 표를 읽는다")
        let clashes = CommandTable.all.flatMap { command in command.keys.filter { $0.origin == .mac && $0.shortcut.scope == .anywhere }.map { (command.id, $0.shortcut) } }
            .filter { taken.contains(norm(binding($0.1.strokes[0]))) }
        #expect(clashes.isEmpty, "\(clashes.map { "\($0.0) \($0.1.text)" })")
    }

    @Test("⌥화살표는 셀 블록에서만 크기를 바꾼다. 글에서는 낱말을 건너뛴다")
    func optionArrows() throws {
        let keymap = Keymap()
        for (key, id) in [("⌥→", "cell.wider"), ("⌥←", "cell.narrower"), ("⌥↓", "cell.taller"), ("⌥↑", "cell.shorter")] as [(String, CommandID)] {
            var own = try #require(Shortcut(key))
            #expect(keymap.command(for: own) == nil)
            own.scope = .table
            #expect(keymap.command(for: own) == nil)
            own.scope = .cells
            #expect(keymap.command(for: own) == id)
        }
    }

    @Test("단축키를 글로 적고 다시 읽는다", arguments: ["⌥L", "⌃N T", "⌥⇧N", "⌘⌥R", "F5", "⌘]", "⌃↩", "⇧⌘S"])
    func text(own: String) throws {
        let parsed = try #require(Shortcut(own))
        #expect(Shortcut(parsed.text) == parsed)
    }
}
