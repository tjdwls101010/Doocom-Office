/// ⌘K의 찾기. 이름, 한컴 용어와 다른 이름, 영어를 본다.
enum CommandSearch {
    struct Result {
        let command: Command
        /// 작을수록 앞에 보인다.
        let score: Int
    }

    /// `name`은 지금 보일 이름이다. 스타일처럼 문서마다 다른 것이 있다.
    static func find(_ query: String, in commands: [Command], name: (Command) -> String = \.name) -> [Result] {
        let found = commands.enumerated().compactMap { index, command in (score(query, command, name(command), isTyping: false) ?? score(query, command, name(command), isTyping: true).map { $0 + 1000 }).map { (index, Result(command: command, score: $0)) } }
        // 점수가 같으면 메뉴의 차례다. 기능과 이름이 같은 스타일('쪽 번호')은 그 뒤다. 앞에 오면 Return이 말없이 문단의 모양을 바꾼다.
        let last = { (own: (Int, Result)) in own.1.command.id.name.hasPrefix("style.apply.") ? 1 : 0 }
        return found.sorted { ($0.1.score, last($0), $0.0) < ($1.1.score, last($1), $1.0) }.map(\.1)
    }

    /// 친 그대로 맞은 것이 먼저고, 끝 글자를 치는 도중으로 읽어야 맞는 것은 모두 그 뒤다. 이름의 앞에서 맞은 것이 가장 가깝고, 다른 이름, 영어, 메뉴의 이름 차례다. 같은 급에서는 짧은 이름이 더 가깝다.
    private static func score(_ query: String, _ command: Command, _ name: String, isTyping: Bool) -> Int? {
        let length = min(name.count, 40)
        if let at = Hangul.position(of: query, in: name, isTyping: isTyping) { return (at == 0 ? 0 : 100) + length }
        if let at = command.terms.compactMap({ Hangul.position(of: query, in: $0, isTyping: isTyping) }).min() { return (at == 0 ? 200 : 300) + length }
        if let at = Hangul.position(of: query, in: command.english, isTyping: isTyping) { return (at == 0 ? 220 : 320) + length }
        // "table insert"처럼 차례를 바꿔 친 영어
        let words = query.lowercased().split(separator: " ")
        let english = command.english.lowercased()
        if words.count > 1, words.allSatisfy({ english.contains($0) }) { return 340 + length }
        return Hangul.position(of: query, in: command.menu.path, isTyping: isTyping) == 0 ? 400 + length : nil
    }
}
