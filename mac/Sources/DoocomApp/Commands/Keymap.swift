/// 단축키마다 어느 명령인가. 기본값에 설정에서 바꾼 것을 얹는다.
///
/// 앞서는 차례는 설정에서 바꾼 것, Mac 표준, 한컴이다. 한 단축키가 다른 단축키의 첫 키면 둘을 함께 켤 수 없으므로 그것도 겹친 것으로 본다.
struct Keymap: Sendable {
    /// 겹쳐서 켜지지 않은 단축키
    struct Loser: Equatable, Sendable {
        let command: CommandID
        let shortcut: Shortcut
        let winner: CommandID
    }

    private(set) var losers: [Loser] = []
    private var commands: [Shortcut: CommandID] = [:]
    private var shortcuts: [CommandID: [Shortcut]] = [:]

    init(commands: [Command] = CommandTable.all, overrides: [CommandID: [String]] = [:]) {
        for command in commands {
            for text in overrides[command.id] ?? [] { Shortcut(text).map { add($0, to: command.id) } }
        }
        for origin in [DefaultShortcut.Origin.mac, .hancom] {
            for command in commands where overrides[command.id] == nil {
                for key in command.keys where key.origin == origin { add(key.shortcut, to: command.id) }
            }
        }
    }

    private mutating func add(_ shortcut: Shortcut, to id: CommandID) {
        if let winner = rival(of: shortcut) {
            losers.append(Loser(command: id, shortcut: shortcut, winner: winner))
        } else {
            commands[shortcut] = id
            shortcuts[id, default: []].append(shortcut)
        }
    }

    /// 설정에서 `id`의 단축키를 `shortcut`으로 바꾼다. 다른 기능에 정해 둔 것과 겹치면 거기서 뺀다. 둘 다 정해 둔 것이면 명령 표에서 앞선 쪽이 이기기 때문이다.
    static func assign(_ shortcut: Shortcut, to id: CommandID, in overrides: inout [CommandID: [String]]) {
        for (other, texts) in overrides where other != id {
            overrides[other] = texts.filter { text in Shortcut(text).map { !clash($0, shortcut) } ?? true }
        }
        overrides[id] = [shortcut.text]
    }

    /// 한쪽이 다른 쪽과 같거나 그 첫 키여서 함께 켤 수 없는가
    private static func clash(_ one: Shortcut, _ other: Shortcut) -> Bool {
        one.scope == other.scope && (one.strokes.starts(with: other.strokes) || other.strokes.starts(with: one.strokes))
    }


    /// `shortcut`과 함께 켤 수 없는 명령
    func rival(of shortcut: Shortcut) -> CommandID? {
        if let same = commands[shortcut] { return same }
        return commands.first { Self.clash($0.key, shortcut) }?.value
    }

    func command(for shortcut: Shortcut) -> CommandID? { commands[shortcut] }
    func command(for text: String) -> CommandID? { Shortcut(text).flatMap { commands[$0] } }

    /// 첫 키가 `strokes`인 더 긴 단축키가 있는가
    func continues(_ strokes: [KeyStroke]) -> Bool { commands.keys.contains { $0.strokes.count > strokes.count && $0.strokes.starts(with: strokes) } }

    func shortcuts(of id: CommandID) -> [Shortcut] { shortcuts[id] ?? [] }

    /// 기본값과 단축키가 다른 명령의 수. 설정에 적힌 것의 수와 다르다: 기본값과 같은 키를 다시 정한 것은 바꾼 것이 아니고, 키를 빼앗겨 꺼진 명령은 바뀐 것이다.
    var changes: Int {
        let usual = Keymap()
        return CommandTable.all.filter { Set(shortcuts(of: $0.id)) != Set(usual.shortcuts(of: $0.id)) }.count
    }
}
