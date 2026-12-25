import AppKit
import DoocomKit

/// 키 하나와 함께 누른 것. 글자가 아니라 키의 자리라, 한글 입력 상태에서도 같다.
struct KeyStroke: Hashable, Sendable {
    let code: UInt16
    let modifiers: Modifiers

    struct Modifiers: OptionSet, Hashable, Sendable {
        let rawValue: Int
        static let control = Modifiers(rawValue: 1)
        static let option = Modifiers(rawValue: 2)
        static let shift = Modifiers(rawValue: 4)
        static let command = Modifiers(rawValue: 8)
    }

    init(code: UInt16, modifiers: Modifiers = []) { (self.code, self.modifiers) = (code, modifiers) }

    init(_ event: NSEvent) {
        code = event.keyCode
        var own: Modifiers = []
        for (flag, modifier) in [(NSEvent.ModifierFlags.control, Modifiers.control), (.option, .option), (.shift, .shift), (.command, .command)]
        where event.modifierFlags.contains(flag) { own.insert(modifier) }
        modifiers = own
    }

    /// `⌥⇧N`처럼 적은 것
    init?(_ text: some StringProtocol) {
        var own: Modifiers = []
        var rest = Substring(text)
        while let first = rest.first, let modifier = Self.signs.first(where: { $0.sign == first })?.modifier, rest.count > 1 {
            own.insert(modifier)
            rest.removeFirst()
        }
        guard let code = Self.codes[String(rest)] else { return nil }
        self.init(code: code, modifiers: own)
    }

    var text: String {
        Self.signs.filter { modifiers.contains($0.modifier) }.map { String($0.sign) }.joined() + (Self.names[code] ?? "?")
    }

    /// 이름이 있는 키인가. 단축키를 새로 받을 때 이름 없는 키는 받지 않는다.
    var isNamed: Bool { Self.names[code] != nil }

    private static let signs: [(sign: Character, modifier: Modifiers)] = [("⌃", .control), ("⌥", .option), ("⇧", .shift), ("⌘", .command)]

    /// ANSI 자판의 키 자리. 번호는 Apple의 HIToolbox `Events.h`에 있다.
    private static let codes: [String: UInt16] = [
        "A": 0x00, "S": 0x01, "D": 0x02, "F": 0x03, "H": 0x04, "G": 0x05, "Z": 0x06, "X": 0x07, "C": 0x08, "V": 0x09, "B": 0x0B, "Q": 0x0C,
        "W": 0x0D, "E": 0x0E, "R": 0x0F, "Y": 0x10, "T": 0x11, "1": 0x12, "2": 0x13, "3": 0x14, "4": 0x15, "6": 0x16, "5": 0x17, "=": 0x18,
        "9": 0x19, "7": 0x1A, "-": 0x1B, "8": 0x1C, "0": 0x1D, "]": 0x1E, "O": 0x1F, "U": 0x20, "[": 0x21, "I": 0x22, "P": 0x23, "L": 0x25,
        "J": 0x26, "'": 0x27, "K": 0x28, ";": 0x29, "\\": 0x2A, ",": 0x2B, "/": 0x2C, "N": 0x2D, "M": 0x2E, ".": 0x2F, "`": 0x32,
        "↩": 0x24, "⇥": 0x30, "Space": 0x31, "⌫": 0x33, "⎋": 0x35, "⌦": 0x75, "↖": 0x73, "↘": 0x77, "⇞": 0x74, "⇟": 0x79,
        // PC 자판의 Insert와 숫자판
        "Insert": 0x72, "Num+": 0x45, "Num-": 0x4E,
        "←": 0x7B, "→": 0x7C, "↓": 0x7D, "↑": 0x7E,
        "F1": 0x7A, "F2": 0x78, "F3": 0x63, "F4": 0x76, "F5": 0x60, "F6": 0x61, "F7": 0x62, "F8": 0x64, "F9": 0x65, "F10": 0x6D, "F11": 0x67, "F12": 0x6F,
    ]
    private static let names = Dictionary(uniqueKeysWithValues: codes.map { ($1, $0) })

    static let escape = KeyStroke(code: 0x35)
}

/// 단축키가 듣는 때. 좁은 것이 앞선다: 셀 블록에서 `S`는 나누기이고, 다른 때에는 글자다.
enum ShortcutScope: Int, Sendable, CaseIterable {
    case anywhere
    /// 커서가 표 안에 있다.
    case table
    case cells
    /// 그림이나 도형을 골랐다.
    case object

    var name: String? {
        switch self {
        case .anywhere: nil
        case .table: "표 안"
        case .cells: "셀 블록"
        case .object: "개체"
        }
    }

    /// 지금 듣는 것들. 앞의 것이 이긴다.
    static func active(in context: SelectionContext) -> [ShortcutScope] {
        switch context.selected.kind {
        case .cells: [.cells, .table, .anywhere]
        case .object: [.object, .anywhere]
        case .caret, .text: context.table == nil ? [.anywhere] : [.table, .anywhere]
        }
    }
}

/// 단축키 하나. 한컴의 `⌃N T`처럼 두 번에 나눠 치는 것도 있다.
struct Shortcut: Hashable, Sendable {
    let strokes: [KeyStroke]
    var scope = ShortcutScope.anywhere

    init(strokes: [KeyStroke], scope: ShortcutScope = .anywhere) { (self.strokes, self.scope) = (strokes, scope) }

    init?(_ text: String) {
        let strokes = text.split(separator: " ").map { KeyStroke($0) }
        guard !strokes.isEmpty, !strokes.contains(nil) else { return nil }
        self.init(strokes: strokes.compactMap { $0 })
    }

    var text: String { strokes.map(\.text).joined(separator: " ") }
    /// 언제 듣는지까지 적은 것
    var fullText: String { text + (scope.name.map { " (\($0))" } ?? "") }
}

/// 명령 표에 적는 기본 단축키. 어느 쪽의 관례인지 적어 두어야 겹칠 때 Mac을 앞세울 수 있다.
struct DefaultShortcut: Sendable {
    enum Origin: Sendable { case mac, hancom }
    let shortcut: Shortcut
    let origin: Origin

    static func mac(_ text: String) -> DefaultShortcut { make(text, .mac) }
    static func hancom(_ text: String, in scope: ShortcutScope = .anywhere) -> DefaultShortcut { make(text, .hancom, scope) }

    private static func make(_ text: String, _ origin: Origin, _ scope: ShortcutScope = .anywhere) -> DefaultShortcut {
        guard var shortcut = Shortcut(text) else { preconditionFailure("명령 표의 단축키 `\(text)`를 읽을 수 없다") }
        shortcut.scope = scope
        return DefaultShortcut(shortcut: shortcut, origin: origin)
    }
}
