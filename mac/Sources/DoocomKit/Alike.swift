import CDoocom
import Foundation

/// 같은 자리에서 같은 기호로 시작하는 문단들과, 그 모양들. 뜻은 엔진의 `Alike`에 있다.
public struct Alike: Decodable, Equatable, Sendable {
    public enum Zone: String, Decodable, Sendable { case body, contents, appendix, table, box }

    public let zone: Zone
    /// 기호 없이 시작하는 글이면 `nil`이다.
    public let mark: String?
    /// 많은 것부터다.
    public let looks: [Look]

    public struct Look: Decodable, Equatable, Sendable {
        public let char: JSONValue
        /// 간격까지 견줄 때만 있다.
        public let para: JSONValue?
        public let paragraphs: [Paragraph]

        public init(char: JSONValue, para: JSONValue?, paragraphs: [Paragraph]) { (self.char, self.para, self.paragraphs) = (char, para, paragraphs) }
    }

    public struct Paragraph: Decodable, Equatable, Sendable {
        public let at: String
        public let page: Int?
        /// 저절로 매긴 번호까지. 길면 앞부분이다.
        public let text: String
        /// 글을 줄였으면 온전한 글의 지문
        public let whole: String?

        public init(at: String, page: Int?, text: String, whole: String? = nil) { (self.at, self.page, self.text, self.whole) = (at, page, text, whole) }

        /// 같은 글인지 견줄 때 쓴다.
        public var words: String { text + (whole ?? "") }
    }

    public init(zone: Zone, mark: String?, looks: [Look]) { (self.zone, self.mark, self.looks) = (zone, mark, looks) }

    /// 엔진의 답을 푼다. 긴 문서에서는 세는 것보다 푸는 것이 오래 걸려, 다른 스레드에서 해도 되게 따로 둔다.
    public static func all(in answer: String) -> [Alike] { (try? JSONDecoder().decode([Alike].self, from: Data(answer.utf8))) ?? [] }
}

extension EngineSession {
    /// `gaps`면 줄 간격과 문단 위아래 간격까지 견준다.
    public func alike(gaps: Bool) -> [Alike] { Alike.all(in: alikeAnswer(gaps: gaps)) }
    public func alikeAnswer(gaps: Bool) -> String { takeString(doocom_query(raw, "alike", JSONValue.object(["gaps": .bool(gaps)]).text)) ?? "" }
}
