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

    /// `shortcut`과 함께 켤 수 없는 명령
    func rival(of shortcut: Shortcut) -> CommandID? {
        if let same = commands[shortcut] { return same }
        func startsWith(_ long: Shortcut, _ short: Shortcut) -> Bool {
            long.inCells == short.inCells && long.strokes.starts(with: short.strokes)
        }
        return commands.first { startsWith($0.key, shortcut) || startsWith(shortcut, $0.key) }?.value
    }

    func command(for shortcut: Shortcut) -> CommandID? { commands[shortcut] }
    func command(for text: String) -> CommandID? { Shortcut(text).flatMap { commands[$0] } }

    /// 첫 키가 `strokes`인 더 긴 단축키가 있는가
    func continues(_ strokes: [KeyStroke]) -> Bool { commands.keys.contains { $0.strokes.count > strokes.count && $0.strokes.starts(with: strokes) } }

    func shortcuts(of id: CommandID) -> [Shortcut] { shortcuts[id] ?? [] }
}
