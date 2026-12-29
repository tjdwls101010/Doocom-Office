import Foundation

/// 엔진의 말을 화면의 말로 바꾼다. 엔진의 말은 CLI와 함께 쓰는 것이라 문단의 주소, 명령의 이름, 인자의 예가 들어 있고 높임말이 아니다.
///
/// 엔진은 이름, 찾는 말, 경로처럼 우리가 쓰지 않은 글을 늘 백틱 안에 두고(`crates/engine/src/quote.rs`), 주소는 문장 앞이나 괄호 안에만 둔다. 그래서 백틱 안을 먼저 떼어 두고 나머지만 바꾼 뒤 제자리에 돌려놓는다.
public enum Wording {
    public static func forPeople(_ engine: String) -> String {
        var quotes: [String] = []
        var text = masked(engine, into: &quotes)
        for lead in [#"^\d+번째 명령 \#(mark): "#, "^인자가 틀렸다: ", "^\(address): ", "^인자가 틀렸다: "] { text = text.replacing(lead, "") }
        text = text.replacing(#"(?s)\.?\s*\#(mark)의 인자 예: .*$"#, "").replacing(#" ?\([^()]*\#(address)[^()]*\)"#, "")
        // 인자의 꼴과 정규식이 틀린 까닭은 라이브러리가 영어로 말한다.
        if text.hasPrefix("정규식을 읽지 못했다") { return "정규식이 맞지 않습니다" }
        if text.range(of: "^(invalid|missing|unknown|duplicate|expected|EOF)[ ,]", options: .regularExpression) != nil { return "입력한 값을 사용할 수 없습니다" }
        return restored(text.components(separatedBy: "\n").map { line($0, quotes) }.joined(separator: "\n"), quotes)
    }

    // MARK: 백틱 안

    /// 떼어 둔 글의 자리에 놓는 글자. 문서나 오류에 나올 일이 없는 사용자 정의 영역이고, 뒤의 수가 몇 번째 글인지다.
    private static let hole = Character("\u{10FFF0}")
    private static let mark = "\u{10FFF0}\\d+\u{10FFF0}"
    private static let address = #"\$?s\d+(/[a-z]+\d*(c\d+)?)*(@\d+)?"#

    /// 울타리의 길이가 같은 백틱끼리 짝이다(CommonMark).
    private static func masked(_ text: String, into quotes: inout [String]) -> String {
        var out = ""
        var rest = text[...]
        while let start = rest.firstIndex(of: "`") {
            let fence = rest[start...].prefix { $0 == "`" }
            out += rest[..<start]
            let inside = rest[fence.endIndex...]
            guard let end = closing(fence.count, in: inside) else {
                out += fence
                rest = inside
                continue
            }
            var own = inside[..<end]
            if own.count > 2, own.hasPrefix(" "), own.hasSuffix(" "), own.dropFirst().hasPrefix("`") || own.dropLast().hasSuffix("`") { own = own.dropFirst().dropLast() }
            out += "\(hole)\(quotes.count)\(hole)"
            quotes.append(String(own))
            rest = inside[inside.index(end, offsetBy: fence.count)...]
        }
        return out + rest
    }

    private static func closing(_ length: Int, in text: Substring) -> Substring.Index? {
        var at = text.startIndex
        while let start = text[at...].firstIndex(of: "`") {
            let run = text[start...].prefix { $0 == "`" }
            if run.count == length { return start }
            at = run.endIndex
        }
        return nil
    }

    private static func restored(_ text: String, _ quotes: [String]) -> String {
        let parts = text.split(separator: hole, omittingEmptySubsequences: false)
        // 홀수 번째 조각이 떼어 둔 글의 번호다.
        return parts.enumerated().map { $0.offset % 2 == 0 ? String($0.element) : "“\(Int($0.element).map { quotes[$0] } ?? "")”" }.joined()
    }

    // MARK: 문장

    private static func line(_ text: String, _ quotes: [String]) -> String {
        let sentences = text.components(separatedBy: ". ")
        let kept = sentences.enumerated().filter { $0.offset == 0 || !isForScripts($0.element, quotes) }
        return kept.map { polite($0.element, isAdvice: $0.offset > 0) }.joined(separator: ". ")
    }

    /// 첫 문장이 까닭이고, 뒤의 것은 어떻게 할지다. 명령이나 인자를 쓰라는 말은 화면에서는 할 수 없는 일이다. 있는 이름을 알려 주는 말은 이름이 인자처럼 생겼어도 남긴다.
    private static func isForScripts(_ sentence: String, _ quotes: [String]) -> Bool {
        guard !sentence.hasPrefix("있는 ") else { return false }
        let own = sentence.split(separator: hole, omittingEmptySubsequences: false).enumerated().filter { $0.offset % 2 == 1 }.compactMap { Int($0.element).map { quotes[$0] } }
        return own.contains { $0.range(of: #"^([a-z_]+([._][a-z_]+)*|--.*|\$.*|doocom .*)$"#, options: .regularExpression) != nil }
    }

    /// 문장의 끝과 쌍점 앞의 "-다"를 "-ㅂ니다"로
    private static func polite(_ sentence: String, isAdvice: Bool) -> String {
        let parts = sentence.components(separatedBy: "다: ")
        return parts.enumerated().map { $0.offset < parts.count - 1 ? raised($0.element + "다", isAdvice) : raised($0.element, isAdvice) }.joined(separator: ": ")
    }

    /// 할 일을 알려 주는 문장이 이 동사로 끝나면 시키는 말이다: "고른다" → "고르세요". "정한다", "못한다", "이어야 한다"처럼 사실을 말하는 "한다"가 있어 "하다"는 시키는 것만 적는다.
    private static let advice = ["고른": "고르", "지운": "지우", "바꾼": "바꾸", "쓴": "쓰", "적는": "적으", "둔": "두", "건": "거", "잡는": "잡으", "넣는": "넣으", "돌린": "돌리", "따로 한": "따로 하", "다시 한": "다시 하", "저장한": "저장하", "실행한": "실행하", "맞춘": "맞추", "만든": "만드", "늘린": "늘리", "선택한": "선택하", "변경한": "변경하", "취소한": "취소하", "붙인": "붙이", "이동한": "이동하"]

    private static func raised(_ text: String, _ isAdvice: Bool) -> String {
        let dot = text.hasSuffix(".") ? "." : ""
        let body = text.dropLast(dot.count)
        guard body.hasSuffix("다"), !isPolite(body), let last = body.dropLast().unicodeScalars.last else { return text }
        let stem = String(body.dropLast())
        // 한글이 아닌 글자 뒤의 "다"는 "hwp다"처럼 이다의 "이"가 준 것이다.
        guard let tail = tail(last) else { return stem + "입니다" + dot }
        if isAdvice, let own = advice.first(where: { stem.hasSuffix($0.key) }) { return stem.dropLast(own.key.count) + own.value + "세요" + dot }
        // 받침 ㅂ(17)을 넣거나 ㄴ(4)과 바꾼다.
        func ending(_ change: Int) -> String { stem.dropLast() + String(UnicodeScalar(UInt32(Int(last.value) + change)) ?? last) + "니다" + dot }
        if stem.hasSuffix("는") { return stem.dropLast() + "습니다" + dot }
        if tail == 4 { return ending(13) }
        if tail != 0 { return stem + "습니다" + dot }
        // 받침이 없으면 이다, 아니다와 형용사이거나, "문서다"처럼 이다의 "이"가 준 것이다.
        let isVerb = ["이", "아니", "크", "하", "르", "모자라", "느리"].contains { stem.hasSuffix($0) } && !stem.hasSuffix("이하")
        return isVerb ? ending(17) : stem + "입니다" + dot
    }

    /// "-ㅂ니다"인가. "아니다"는 "니다"로 끝나도 아니다.
    private static func isPolite(_ text: Substring) -> Bool { text.hasSuffix("니다") && text.dropLast(2).unicodeScalars.last.flatMap(tail) == 17 }

    /// 앞말에 맞는 조사를 붙인다: `"0.5.0"`에는 "으로", `"0.4.9"`에는 "로". 숫자는 읽는 소리(영, 일, 이…)의 받침을 본다. `closed`는 받침이 있을 때, `open`은 없을 때의 것이다. "로"는 ㄹ 받침 뒤에서도 받침이 없을 때처럼 붙는다.
    public static func with(_ closed: String, _ open: String, after text: String) -> String {
        let digits = Array("영일이삼사오육칠팔구".unicodeScalars)
        let last = text.unicodeScalars.last.map { $0.properties.numericType == .decimal && $0.isASCII ? digits[Int($0.value) - 48] : $0 }
        let tail = last.flatMap(tail) ?? 0
        return text + (tail == 0 || tail == 8 && closed == "으로" ? open : closed)
    }

    /// 한글 음절의 받침 번호. 한글이 아니면 `nil`이다.
    private static func tail(_ letter: Unicode.Scalar) -> Int? { (0xAC00...0xD7A3).contains(letter.value) ? Int(letter.value - 0xAC00) % 28 : nil }
}

extension String {
    fileprivate func replacing(_ pattern: String, _ new: String) -> String { replacingOccurrences(of: pattern, with: new, options: .regularExpression) }
}
