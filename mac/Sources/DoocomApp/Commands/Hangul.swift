import Foundation

/// 첫소리와 치다 만 글자로 찾기
enum Hangul {
    private static let leads = Array("ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ")
    /// 입력기가 하나로 합친 자음. 첫소리 둘을 이어 친 것으로 본다.
    private static let merged: [Character: String] = [
        "ㄳ": "ㄱㅅ", "ㄵ": "ㄴㅈ", "ㄶ": "ㄴㅎ", "ㄺ": "ㄹㄱ", "ㄻ": "ㄹㅁ", "ㄼ": "ㄹㅂ", "ㄽ": "ㄹㅅ", "ㄾ": "ㄹㅌ", "ㄿ": "ㄹㅍ", "ㅀ": "ㄹㅎ", "ㅄ": "ㅂㅅ",
    ]

    /// 음절을 첫소리·가운뎃소리·끝소리의 번호로 나눈다.
    private static func parts(_ character: Character) -> (lead: Int, vowel: Int, tail: Int)? {
        guard let scalar = character.unicodeScalars.first, character.unicodeScalars.count == 1, (0xAC00...0xD7A3).contains(scalar.value) else { return nil }
        let index = Int(scalar.value) - 0xAC00
        return (index / 588, index % 588 / 28, index % 28)
    }

    static func initials(_ text: String) -> String { String(text.map { parts($0).map { leads[$0.lead] } ?? $0 }) }

    static func matches(_ query: String, in text: String) -> Bool { position(of: query, in: text) != nil }

    /// `text`에서 `query`가 시작하는 곳(빈칸과 대소문자는 보지 않는다). 첫소리만 친 글자는 그 소리로 시작하는 모든 음절과 맞고, 마지막 글자는 받침을 아직 치지 않은 것으로도 본다.
    static func position(of query: String, in text: String) -> Int? {
        let query = normalized(query).flatMap { merged[$0].map(Array.init) ?? [$0] }
        let text = normalized(text)
        guard !query.isEmpty, query.count <= text.count else { return nil }
        return (0...(text.count - query.count)).first { start in
            query.indices.allSatisfy { same(query[$0], text[start + $0], isLast: $0 == query.count - 1) }
        }
    }

    private static let vowels = ["ㅏ", "ㅐ", "ㅑ", "ㅒ", "ㅓ", "ㅔ", "ㅕ", "ㅖ", "ㅗ", "ㅗㅏ", "ㅗㅐ", "ㅗㅣ", "ㅛ", "ㅜ", "ㅜㅓ", "ㅜㅔ", "ㅜㅣ", "ㅠ", "ㅡ", "ㅡㅣ", "ㅣ"]
    private static let tails = ["", "ㄱ", "ㄲ", "ㄱㅅ", "ㄴ", "ㄴㅈ", "ㄴㅎ", "ㄷ", "ㄹ", "ㄹㄱ", "ㄹㅁ", "ㄹㅂ", "ㄹㅅ", "ㄹㅌ", "ㄹㅍ", "ㄹㅎ", "ㅁ", "ㅂ", "ㅂㅅ", "ㅅ", "ㅆ", "ㅇ", "ㅈ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ"]

    /// 두벌식으로 누르는 차례대로의 낱자
    private static func keys(_ text: String) -> String {
        normalized(text).map { parts($0).map { "\(leads[$0.lead])\(vowels[$0.vowel])\(tails[$0.tail])" } ?? merged[$0] ?? String($0) }.joined()
    }

    /// 입력기를 거치지 않고 누른 키들(`ㅎㅗㅣㅇㅡㅣ`나 `ㅎㅇㄹ`)로 시작하거나 그것이 든 것. 목록에서 이름을 쳐 고를 때 쓴다. 시작하는 것이 먼저다.
    static func first(typed: String, in names: [String]) -> Int? {
        guard !typed.isEmpty else { return nil }
        let own = keys(typed)
        return names.firstIndex { keys($0).hasPrefix(own) || position(of: typed, in: $0) == 0 } ?? names.firstIndex { keys($0).contains(own) || matches(typed, in: $0) }
    }

    /// 파일의 이름은 낱자로 풀린 채(NFD) 올 때가 많다. 합쳐야 음절로 볼 수 있다.
    private static func normalized(_ text: String) -> [Character] { Array(text.precomposedStringWithCanonicalMapping.lowercased()).filter { !$0.isWhitespace } }

    private static func same(_ typed: Character, _ own: Character, isLast: Bool) -> Bool {
        if typed == own { return true }
        guard let own = parts(own) else { return false }
        if let lead = leads.firstIndex(of: typed) { return own.lead == lead }
        guard isLast, let typed = parts(typed) else { return false }
        return typed.tail == 0 && typed.lead == own.lead && typed.vowel == own.vowel
    }
}
