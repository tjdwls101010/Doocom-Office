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

    /// `text`에서 `query`가 시작하는 곳(빈칸과 대소문자는 보지 않는다). 첫소리만 친 글자는 그 소리로 시작하는 모든 음절과 맞고, 마지막 글자는 아직 다 치지 않은 것으로도 본다.
    ///
    /// `isTyping`이면 치는 도중의 끝 글자를 더 넓게 읽는다: '호'는 '회'가 될 수 있고, '횡'의 받침은 다음 글자의 첫소리일 수 있다. 친 그대로 맞은 것과 섞으면 '글'에 '그림'이 앞서므로 따로 묻는다.
    static func position(of query: String, in text: String, isTyping: Bool = false) -> Int? { Pattern(query, isTyping: isTyping)?.first(in: Letters(text)) }

    /// 찾기 좋게 풀어 둔 글. 합친 음절의 UTF-16이고 빈칸이 없다. 긴 글을 여러 번 찾을 때는 이것을 두고 쓴다.
    struct Letters: Sendable {
        fileprivate private(set) var units: [UInt16] = []
        /// 낱말이 시작하는 곳인가
        fileprivate private(set) var starts: [Bool] = []

        /// 파일의 이름은 낱자로 풀린 채(NFD) 올 때가 많아 먼저 합친다. 문단 사이에는 어떤 말과도 맞지 않는 것을 남겨, 앞 문단의 끝과 뒤 문단의 처음이 이어져 맞지 않게 한다.
        init(_ text: String) {
            let all = Array(text.precomposedStringWithCanonicalMapping.lowercased().utf16)
            units.reserveCapacity(all.count)
            starts.reserveCapacity(all.count)
            var isStart = true
            for unit in all {
                if Hangul.isSpace(unit), unit != 0x0A { isStart = true; continue }
                units.append(unit)
                starts.append(isStart)
                // 괄호나 따옴표, 줄바꿈의 뒤도 낱말의 처음이다.
                isStart = unit < 0x80 && !Hangul.isPlain(unit) || (0x2000...0x303F).contains(unit)
            }
        }
    }

    fileprivate static func isSpace(_ unit: UInt16) -> Bool { unit <= 0x20 || unit == 0xA0 || unit == 0x3000 || (0x2000...0x200B).contains(unit) || unit == 0x85 || unit == 0x2028 || unit == 0x2029 }
    fileprivate static func isPlain(_ unit: UInt16) -> Bool { (0x30...0x39).contains(unit) || (0x61...0x7A).contains(unit) }

    /// 찾는 말. 글자마다 맞는 음절들이 한글 코드에서 이어져 있어, 그 글자이거나 그 범위에 드는지만 보면 된다.
    struct Pattern {
        private typealias Step = (own: UInt16, from: UInt16, to: UInt16)
        /// 마지막 글자를 읽는 길들. '횡'은 '횡'이거나, '회의'를 치다 ㅇ이 받침으로 붙은 것이다.
        private let ways: [[Step]]
        /// 첫소리만 쳤는가. 긴 글에서는 거의 늘 맞아 쓸모가 없다.
        let isInitials: Bool

        /// 빈칸뿐이면 없다.
        init?(_ query: String, isTyping: Bool = true) {
            let letters = query.precomposedStringWithCanonicalMapping.lowercased().filter { !$0.isWhitespace }.flatMap { merged[$0].map(Array.init) ?? [$0] }
            guard let last = letters.last else { return nil }
            func exactly(_ letter: Character) -> [Step] { String(letter).utf16.map { ($0, $0, $0) } }
            func starting(_ lead: Int, _ own: UInt16) -> Step { (own, UInt16(0xAC00 + lead * 588), UInt16(0xAC00 + lead * 588 + 587)) }
            func step(_ letter: Character) -> [Step] { leads.firstIndex(of: letter).map { [starting($0, String(letter).utf16.first ?? 0)] } ?? exactly(letter) }
            let head = letters.dropLast().flatMap(step)
            isInitials = letters.allSatisfy(leads.contains)
            guard let own = parts(last) else {
                ways = [head + step(last)]
                return
            }
            let base = 0xAC00 + (own.lead * 21 + own.vowel) * 28
            guard own.tail > 0 else {
                // ㅗ까지 쳤으면 ㅘ, ㅙ, ㅚ가 될 수 있다. 이런 것들은 코드에서 바로 뒤에 있다.
                let more = !isTyping ? 0 : vowels[own.vowel].count == 1 ? vowels[(own.vowel + 1)...].prefix { $0.count == 2 && $0.hasPrefix(vowels[own.vowel]) }.count : 0
                ways = [head + [(UInt16(base), UInt16(base), UInt16(base + more * 28 + 27))]]
                return
            }
            guard isTyping else {
                ways = [head + exactly(last)]
                return
            }
            // 겹받침은 뒤의 낱자만 다음 글자로 간다.
            let tail = tails[own.tail]
            let rest = tails.firstIndex(of: String(tail.dropLast())) ?? 0
            let closed = UInt16(base + own.tail)
            let grown = tail.count == 1 ? tails[(own.tail + 1)...].prefix { $0.count == 2 && $0.hasPrefix(tail) }.count : 0
            // ㄱ 바로 뒤의 ㄲ은 ㄱ에서 자란 것이 아니다. 그래도 맞는 것으로 본다: ㄳ까지 이어진 범위가 된다.
            let reach = tail == "ㄱ" ? 2 : grown
            var ways = [head + [(closed, closed, closed + UInt16(reach))]]
            if let next = tail.last.flatMap({ leads.firstIndex(of: $0) }) {
                let open = UInt16(base + rest)
                ways.append(head + [(open, open, open), starting(next, 0)])
            }
            self.ways = ways
        }

        func first(in text: Letters) -> Int? { ways.compactMap { find($0, in: text, isLoose: true) }.min() }

        /// 긴 글에서 찾는다. 낱말의 처음에서 시작하거나, 한 낱말의 안에 든 두 글자부터다. '의사'가 '회의 사진'에 맞으면 엉뚱한 것이 너무 많이 나온다.
        func firstWord(in text: Letters) -> Int? { ways.compactMap { find($0, in: text, isLoose: false) }.min() }

        private func find(_ steps: [Step], in text: Letters, isLoose: Bool) -> Int? {
            let (first, count) = (steps[0], steps.count)
            return text.units.withUnsafeBufferPointer { units in
                steps.withUnsafeBufferPointer { steps in
                    guard count <= units.count else { return nil }
                    search: for start in 0...(units.count - count) {
                        guard units[start] == first.own || units[start] >= first.from && units[start] <= first.to else { continue }
                        var at = 1
                        while at < count {
                            let (unit, step) = (units[start + at], steps[at])
                            guard unit == step.own || unit >= step.from && unit <= step.to else { continue search }
                            at += 1
                        }
                        if isLoose || text.starts[start] || count > 1 && !text.starts[(start + 1)..<(start + count)].contains(true) { return start }
                    }
                    return nil
                }
            }
        }

        /// 찾은 말과 그 앞뒤의 몇 글자. 한 줄에 보이게 줄바꿈은 빈칸이 된다.
        func around(in text: String, before: Int = 10, after: Int = 40) -> String? {
            let plain = Array(text.precomposedStringWithCanonicalMapping)
            guard let start = firstWord(in: Letters(text)) else { return nil }
            // 빈칸을 뺀 자리를 빈칸이 있는 글의 자리로 옮긴다.
            var units = 0
            guard let at = plain.indices.first(where: { index in
                let own = plain[index].lowercased().utf16.filter { $0 == 0x0A || !Hangul.isSpace($0) }.count
                defer { units += own }
                return own > 0 && units >= start
            }) else { return nil }
            let (from, to) = (max(0, at - before), min(plain.count, at + after))
            let line = String(plain[from..<to]).split(whereSeparator: \.isWhitespace).joined(separator: " ")
            return (from > 0 ? "…" : "") + line + (to < plain.count ? "…" : "")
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
}
