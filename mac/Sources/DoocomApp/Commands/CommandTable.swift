/// 모든 기능의 표. 기능을 더하려면 해당 메뉴의 파일에 한 줄을 적는다. 메뉴·⌘K·단축키 표에는 저절로 나타나고, 리본에 둘지는 `RibbonLayout`이 정한다.
enum CommandTable {
    static let all: [Command] = file + edit + view + insert + format + page + table + tools + application

    private static let byID = Dictionary(uniqueKeysWithValues: all.map { ($0.id, $0) })

    static subscript(id: CommandID) -> Command {
        guard let command = byID[id] else { preconditionFailure("명령 표에 `\(id)`가 없다") }
        return command
    }

    static func find(_ id: CommandID) -> Command? { byID[id] }
}
